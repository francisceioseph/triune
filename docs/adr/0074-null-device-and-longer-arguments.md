# ADR-0074: Add `/dev/null`, let `execve` take 8192 octets of arguments, and write `printf`

- **Status:** Accepted
- **Date:** 2026-12-20
- **Affects:** [os/interface.md](../../os/interface.md) §1 to §3 and §6, the kernel and the C library of Triune OS, `/bin/printf`

## Context

The shell runs scripts since [ADR-0071](0071-shell-scripts.md), but three things still stop many that come from elsewhere:

- They write to `/dev/null` what they do not want to see. Here, `> /dev/null` made a file of that name on the disk, and `< /dev/null` failed.
- They write with `printf`, which Triune OS did not have.
- They give a program every name that a glob finds. `execve` took 16 arguments of at most 255 octets each, as [ADR-0041](0041-environment.md) decided, so `cat *.txt` failed in a folder of 16 files, and `sh -c` with a command of 256 octets failed too.

The first and the third change the interface of the kernel, which ADR-0071 left as it was.

## Decision

### 1. `/dev/null`

It is the device with major number 4. A read gives 0 octets, the end of the file. A write takes everything, gives the count back, and does not look at what it was given. `lseek` gives 0, as on Linux. `ioctl` gives `ENOTTY`, and `ppoll` finds it always ready. `mkfs` puts it on the system disk.

### 2. The limit of `execve`

One limit takes the place of the four of ADR-0041, which counted arguments, variables, the octets of one string and the octets of all:

- the strings of the arguments and the environment, their 0s included, and 8 octets for the pointer to each, are together at most 8192 octets (`ARG_MAX`). The 0 that ends each array is not counted. Past the limit, the call fails with `E2BIG`.

So 910 empty arguments fit, or 431 names of ten octets without an environment, or one string of 8183 octets. Every call that the old limits allowed still fits: 4096 octets of strings and 48 pointers are 4480 octets.

A string that is at an address which is not mapped gives `EFAULT`, where it gave `E2BIG`.

The strings are now in the order of the arrays, the first argument at the lowest address, as on Linux. The kernel copies them in one piece.

### 3. `printf`

`/bin/printf` is a program in TObjC, as `echo` is, with what POSIX asks of it except floating point: the conversions `d i u o x X c s b %`, the flags `-`, `+`, space, `#` and `0`, a width and a precision that may be `*`, the escapes, and a format that is used again while arguments are left. `os/tests/sh/printf.sh` compares it with the one in `dash`.

`TOData` in `System` lets programs add octets of any value with `append(octets:count:)`, which was for that module only, because a `TOString` cannot hold a 0.

## Alternatives considered

### `/dev/null` in the shell

The shell could know the name and open nothing. Programs that open it themselves, as many do, would still fail.

### Count the arguments, with a higher limit

256 arguments and 4096 octets, say. A count needs an array of that size in the kernel and protects nothing that the total does not: an empty argument also takes room, 9 octets.

### A larger stack

Linux allows megabytes, a quarter of the stack. Here the arguments live at the top of a stack of 8 pages, 17 496 trytes, and 8192 octets leave more than half of it to the program. With 16 pages, `fork` would copy 8 pages more for every process, for a case that is rare. `xargs` is the usual answer to longer lists, when a script needs it.

### `printf` inside the shell

`dash` has it built in, which saves a `fork` and an `execve` for each call. It would also save them for `echo` and `test`, which are programs here too. Whether the shell should have them inside is one question for all three, and is left for when a script is too slow.

## Consequences

- Scripts that silence a command or test whether one exists work as they are.
- A glob of some hundreds of names reaches a program. A longer one still fails with "Argument list too long".
- A program that is started with a full 8192 octets has 9304 trytes of stack left, where it had about 13 000 at worst.
- The kernel keeps 8192 trytes for the strings instead of 4096, and no longer needs two arrays of pointers on its stack.
- A disk that was made before this has no `/dev/null`. `tos run --fresh` makes a new one.
