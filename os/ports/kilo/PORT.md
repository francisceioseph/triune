# kilo

**Status:** Draft. A small text editor for the terminal by Salvatore Sanfilippo, under the [BSD 2-clause license](LICENSE).

| | |
|---|---|
| Source | https://github.com/antirez/kilo |
| Commit | `323d93b29bd89a2cb446de90c4ed4fea1764176e`, of 2025-01-04 |
| Program | `/bin/kilo` |

| File here | There | SHA-256 as it came | Changes |
|-----------|-------|--------------------|---------|
| `kilo.c` | `kilo.c` | `4a44dd0e41670a9e49ecccb338ee199334f0dd472fc7f86467569cf99c391abe` | one line, see below |
| `LICENSE` | `LICENSE` | `b4a76f8575c0d9f3f927988133e6d9a24a55bca1d8e1ce094b30e7c44bcc9eb6` | none |

## Changes

- **`editorReadKey`** waits for a key again when a signal interrupts the wait: `read` gives −1, and `errno` is `EINTR`. Triune OS does not start an interrupted call again ([ADR-0045](../../../docs/adr/0045-signals-and-process-groups.md)), so without this kilo ended when the window changed its size. Linux starts it again after a handler set with `signal`, and the changed line works there too.

## Using it

```text
/ $ kilo /etc/demo.sh
```

Ctrl-S saves, Ctrl-Q quits, and Ctrl-F finds. Files of C and C++ have colors. It knows only ASCII, and has no undo: `edit` is the editor of this system.
