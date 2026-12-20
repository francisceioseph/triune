# zForth

**Status:** Draft. A small Forth by Ico Doornekamp, under the [MIT license](LICENSE).

| | |
|---|---|
| Source | https://github.com/zevv/zForth |
| Commit | `41db72d165c1539d57f3f79970fc57ea881a79dc`, of 2025-08-15 |
| Program | `/bin/zforth` |
| Words | `/lib/zforth/core.zf` |

| File here | There | SHA-256 as it came | Changes |
|-----------|-------|--------------------|---------|
| `zforth.c` | `src/zforth/zforth.c` | `a8f5f83f72658fda1a1ed83647a44762b296922417c0733c9e7c98b641a9bd65` | none |
| `zforth.h` | `src/zforth/zforth.h` | `481c9ebd62a39d6946e100003c547bc2efcf70d88501ca4ed966377fcbe97f7c` | none |
| `zfconf.h` | `src/linux/zfconf.h` | `7f892677876512bbc708a6d2a922aeb6bf914618a2fa141d6be3d0a340141990` | configured, see below |
| `main.c` | `src/linux/main.c` | `62641c851815b90b65af370bbe72de85c95e094d81c8d76869b4b3813410647c` | one, see below |
| `root/lib/zforth/core.zf` | `forth/core.zf` | `d1f1c4ca8d4732f8b12d81ddc01f748054e0468c67aba17ca5dd788dc754f25f` | none |
| `LICENSE` | `LICENSE` | `236c96ba448f732e78bc2fcf2fa64b4c56c181300df776cbaa3a1d407c3f888e` | none |

## Changes

- **`zfconf.h`** is the file that zForth asks each system to adjust. A cell is an `int`, and not a `float`, which Tri-C does not have, so numbers are written with `%d` and read with `%d`. The atmega8 version of zForth has integer cells too.
- **`main.c`** has no word `sin`, system call 129, and does not include `<math.h>`: there is no floating point. `core.zf` still defines `sin`, which says `unhandled syscall 129`.

## Using it

```text
/ $ zforth -q /lib/zforth/core.zf
: square dup * ;
7 square .
49
```

`core.zf` defines most of the language, and other files may follow it. `quit`, or Ctrl-D, ends the program. The first line it writes is an address, as on other systems.
