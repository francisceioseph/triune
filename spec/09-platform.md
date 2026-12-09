# 9. Platform

**Status:** Draft. Only the minimal environment is defined so far; the full platform (devices, firmware and the boot protocol) will follow in milestone M3.

A **platform** is everything around the processor that software can observe: which addresses hold memory, the state of the machine when it starts, how a program is loaded, and how it talks to the outside world. This chapter defines the platform that TVM provides.

## 9.1 The minimal environment

The **minimal environment** runs one program with no operating system, no firmware and no devices. It exists so that TVM, the assembler, the compiler and the conformance tests can run programs without the full platform. Programs reach the outside world only through environment calls (§9.4), which TVM services itself.

The program runs in mode M and may use the privileged architecture of [chapter 7](07-privileged.md), for example to test traps (§9.4).

> **Note.** This plays the role that a "proxy kernel" or semihosting interface plays for other ISAs. Once Triune OS exists, programs will make the same `ECALL`s to the kernel instead ([ADR-0013](../docs/adr/0013-minimal-tvm-environment.md)).

## 9.2 Memory map

| Addresses | Contents |
|-----------|----------|
| negative addresses | not backed: reserved for the supervisor ([§3.1](03-memory-model.md#31-address-space)) |
| 0 … 19 682 | not backed, so that null pointers trap |
| 19 683 … 19 683 + *S* − 1 | RAM: *S* trytes, starting at `0h1000` (= 19683) |
| above the RAM | not backed |

An access to a non-backed address raises an access fault ([§5.10](05-base-instructions.md#510-exceptions)).

The RAM size *S* MUST be a positive multiple of 3⁹ = 19 683. TVM SHOULD let the user choose it and MUST default to 3¹⁵ = 14 348 907 trytes, so that the default RAM ends just before `0h101000` (= 14368590).

## 9.3 Reset state

When the minimal environment starts a program:

- Every tryte of RAM is 0, except those the program image sets (§9.5).
- `pc` holds the image's entry address. It MUST be a multiple of 3 inside RAM, or the image is rejected.
- `sp` holds the first address above RAM, 19 683 + *S*. This is a multiple of 3, and the stack grows down from it.
- Every other register holds 0.
- The hart is in mode M, and every CSR ([§7.2](07-privileged.md#72-control-and-status-registers)) holds 0.

## 9.4 Environment calls

In the minimal environment, an `ECALL` executed in mode M does not trap and does not stop the machine. TVM performs the service whose number is in `a5`, with arguments in `a0` … `a4`, writes the result to `a0`, and continues at `pc + 3`. No other register or memory changes, except as the service describes.

| `a5` | Service | Arguments | Result in `a0` |
|-----:|---------|-----------|----------------|
| 1 | `exit` | `a0` = status | does not return |
| 2 | `write` | `a0` = descriptor (1 or 2), `a1` = address, `a2` = count | octets written, or an error |
| 3 | `read` | `a0` = descriptor (0), `a1` = address, `a2` = count | octets read (0 at end of input), or an error |

- `exit` stops TVM. The host process exits with status wrapU(`a0`, 8) ([§6.3](06-binary-extension.md#63-conventions)).
- `write` sends the octets in trytes `a1` … `a1 + a2 − 1` to standard output (1) or standard error (2). Every tryte MUST be an octet (0 … 255); otherwise nothing is written and the result is `EINVAL`.
- `read` stores up to `a2` octets from standard input in trytes starting at `a1`.
- Descriptors 0, 1 and 2 are standard input, output and error. They are the only descriptors.

Errors are returned as negative numbers:

| Result | Name | Meaning |
|-------:|------|---------|
| −9 | `EBADF` | the descriptor is not valid for this service |
| −14 | `EFAULT` | the buffer is not entirely inside RAM |
| −22 | `EINVAL` | a negative count, or a tryte that is not an octet |
| −38 | `ENOSYS` | no service has this number |

> **Note.** The error values are those of Linux, so that C code ported later finds familiar numbers.

### Other exceptions

Every other trap, including an `ECALL` from mode U or S, is taken as [§7.7](07-privileged.md#77-taking-a-trap) describes. If the `xtvec` it would use holds 0, TVM instead stops, reports the exception, `pc` and the instruction word ([§5.10](05-base-instructions.md#510-exceptions)) and exits with a non-zero status. `EBREAK` enters TVM's debugger if one is attached and otherwise behaves the same way.

> **Note.** `mtvec` is 0 at reset, so a program that never writes a CSR stops at its first exception, as it did before chapter 7 existed. No device raises an interrupt in the minimal environment; software in M can still raise the S interrupts by writing `mip`.

## 9.5 Program images

A program is loaded from a **TRIUNE image**, a text file that lists the contents of RAM. It is meant to be easy to write and to read by hand. A linker writes the same format when it combines objects ([chapter 12](12-objects-and-linking.md)).

The file is ASCII text, read line by line. A `#` starts a comment that runs to the end of the line. Blank lines are ignored. The lines are:

| Line | Meaning |
|------|---------|
| `TRIUNE-IMAGE 1` | the header; it MUST be the first non-blank, non-comment line |
| `entry` *address* | the initial `pc`; exactly one such line |
| `segment` *address* | the following data starts at *address* |
| `t` *value* … | one tryte per value, at consecutive addresses |
| `w` *value* … | one word per value, 3 trytes each, little-endian ([§3.2](03-memory-model.md#32-multi-tryte-values)) |

Values and addresses use any notation of [§1.4](01-data-types.md#14-textual-notation): decimal, `0t` or `0h`. A loader MUST reject an image that has no header or no `entry`, data before the first `segment`, a tryte value outside ±9 841, data outside RAM, or two segments that write the same tryte.

**Example.** This image prints "Hello, world!" and exits with status 0.

```
TRIUNE-IMAGE 1
entry   0h1000
segment 0h1000
w 0h20AZ1      # ADDI  a5, zero, 2     service: write
w 0h105Z1      # ADDI  a0, zero, 1     descriptor: standard output
w 0h652        # AUIPC a1, 0           a1 <- address of this instruction
w 0h1U66Z1     # ADDI  a1, a1, 21      a1 <- address of the message
w 0h1L07Z1     # ADDI  a2, zero, 14    count: 14 octets
w 0h91         # ECALL
w 0h10AZ1      # ADDI  a5, zero, 1     service: exit
w 0h5Z1        # ADDI  a0, zero, 0     status 0
w 0h91         # ECALL
t 72 101 108 108 111 44 32 119 111 114 108 100 33 10   # "Hello, world!\n"
```

The `AUIPC` sits at 19 689, so the message starts 21 trytes later, at 19 710: just after the 9 instructions (27 trytes) that begin at 19 683.

| Word | Value |
|------|------:|
| `0h20AZ1` (= 1070146) | `ADDI a5, zero, 2` |
| `0h105Z1` (= 535060) | `ADDI a0, zero, 1` |
| `0h652` (= 4511) | `AUIPC a1, 0` |
| `0h1U66Z1` (= 11282707) | `ADDI a1, a1, 21` |
| `0h1L07Z1` (= 7445251) | `ADDI a2, zero, 14` |
| `0h91` (= 244) | `ECALL` |

## 9.6 Open questions

These questions are deferred to milestone M3.

- Devices, memory-mapped I/O and the interrupts they raise.
- The boot protocol of a full system: where firmware starts and how it loads Triune OS.
- Whether the minimal environment needs more services (time, command-line arguments) for the conformance tests.
