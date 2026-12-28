# Tutorial 5: A program made on the machine

**Status:** Draft

This chapter writes a C program on Triune OS, compiles it there, and looks at the code that comes out. It takes about twenty minutes. You need nothing but the system:

```bash
cargo run --release -p tos -- run
```

## 1. Write it

Open an editor in your home folder:

```sh
edit trits.c
```

The program shows numbers in balanced ternary. Type it, save it and leave:

```c
#include <stdio.h>
#include <stdlib.h>

/* The trits of n, the most significant first. */
static void show(int n) {
    if (n == 0)
        return;
    int digit = n % 3;
    if (digit == 2)
        digit = -1;
    if (digit == -2)
        digit = 1;
    show((n - digit) / 3);
    putchar("T01"[digit + 1]);
}

int main(int argc, char **argv) {
    for (int i = 1; i < argc; i++) {
        printf("%s = 0t", argv[i]);
        show(atoi(argv[i]));
        putchar('\n');
    }
    return 0;
}
```

Why the two tests? C rounds a division toward zero, so the remainder of 5 by 3 is 2, and there is no trit 2. But 2 is 3 − 1: the trit is `T`, and one more goes to the next place. `(n - digit) / 3` does that by itself.

## 2. Compile it

```sh
cc -o trits trits.c
./trits 6 -6 42
```

```
6 = 0t1T0
-6 = 0tT10
42 = 0t1TTT0
```

Compare the first two lines. The number with the other sign has each `1` as a `T` and each `T` as a `1`, and needs no sign of its own.

`cc` did three things. It made assembly of the C, the assembler made an object of that, and the linker put the object together with the start of every program and the addresses of the C library. Each step can be had alone:

| Command | Makes | Look at it with |
|---------|-------|-----------------|
| `cc -E trits.c` | the text after `#include` and `#define` | it goes to the terminal |
| `cc -S trits.c` | `trits.s`, the assembly | `more trits.s` |
| `cc -c trits.c` | `trits.tob`, the object | `more trits.tob` |
| `cc -o trits trits.tob` | the program | `./trits 25` |

An object is a text as well: each line that begins with `w` is one instruction, with its number in base 27 and what it means.

## 3. Read the code

A smaller function shows more. Put this in `sign.c`:

```c
int sign(int n) {
    switch (n < 0 ? -1 : n > 0) {
    case -1: return 'T';
    case 0: return '0';
    default: return '1';
    }
}
```

Run `cc -S sign.c`, and find this line in `sign.s`:

```
        B3 a0, zero, +1, +2, +3
```

`zero` is a register that always holds 0. `B3` compares two registers and goes one of three ways: one instruction on if the first is less, two if they are equal, three if it is greater. A `switch` with many cases uses it to throw away half of them at each step, and finds the middle one without a second test.

## 4. Make it

A `makefile` remembers the commands. The lines with `cc` begin with a tab:

```make
trits: trits.tob
	cc -o trits trits.tob

trits.tob: trits.c
	cc -c trits.c
```

```sh
make
make
```

The second `make` finds nothing to do. Change `trits.c`, and it compiles again.

## 5. What is missing

`cc` is a small compiler: [ADR-0124](../adr/0124-a-small-c-on-triune-os.md) says what it leaves out, and it says so itself when it meets it. Its four modules in [os/user/lib/to](../../os/user/lib/to) are 5 300 lines, made to be read. Good places to begin:

- `binary` in [CCompiler.to](../../os/user/lib/to/CCompiler.to) turns an operator into instructions. Multiplications by a power of 2 are only made short for pointers and ternary types. Can you do it for `int`, whose result must be wrapped?
- `select`, in the same file, is the search with `B3`.
- `folded` in [CParser.to](../../os/user/lib/to/CParser.to) computes with constants. What does `cc` do with `n * 1`?
