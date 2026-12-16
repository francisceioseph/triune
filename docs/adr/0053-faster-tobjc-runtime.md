# ADR-0053: Find methods and count references in a few instructions

- **Status:** Proposed
- **Date:** 2026-12-16
- **Affects:** `tobjc/runtime/`, the C that `tobjc` emits, the Foundation and `System`, `tricc`, the kernel

## Context

A profile of a shell session after M12e (`ls -l /bin`, `sort`, `ls /bin | wc -l` and three empty lines) showed where 25.8 million instructions went:

| Where | Share |
|---|---:|
| `bit` and `has`, in the kernel's `signal_deliver` | 22.0% |
| `load`, in the kernel: the octets of a program into its pages | 19.7% |
| `memmove_t`, in the kernel | 10.8% |
| the method lookup (`to_msgSend`, `to_lookup`, `to_find`, `cache_get`, `slot`) | about 10% |

Three causes stood out:

- **A message was slow.** `to_msgSend` saved seven registers and went through four functions in C, even when the cache of the class had the method.
- **The C that `tobjc` wrote kept objects out of registers.** `to_clear(&x)` takes the address of `x`, so each local variable that held an object lived in memory, where a pointer is 8 octets: four instructions to load and three to store.
- **`tricc` used the machine badly.** A call through a cast, as each message is, loaded an address into a register and jumped through it. Arguments were computed in one register and moved to another. Each `return` repeated the whole epilogue.

The size of a program also costs time: `load` runs over each tryte of it at every `execve`.

## Decision

### 1. `to_msgSend` searches the cache itself

`to_msgSend` and `to_msgSendSuper` look in the cache of the class with registers that carry no argument, in 16 instructions for a hit at the first slot, and jump to the method. Only a miss saves the arguments and calls C: `IMP to_lookup(Class cls, SEL sel)`, which replaces the two lookups of [ADR-0031](0031-tobjc-runtime-abi.md).

The cache is a table of two words for each entry, the selector's address and the implementation's. It has 9, 27, 81, … slots, and 9 more entries after the last slot. A search starts at slot *sel* mod *size*, rounded down (`REM.F`), and goes forward to the entry or to an empty one. The last entry is always empty, so a search never wraps around. The table grows when it is half full, or when a run of entries reaches the end.

### 2. Counts are in TAS, and tell whether weak references exist

`refcount` counts 3 for each reference. Its lowest trit is free to hold a fact about the object:

| `refcount` | Meaning |
|---|---|
| −1 | never freed |
| 3*n* | *n* references |
| 3*n* − 1 | *n* references, and there may be weak ones |
| 0 | being freed |

`to_retain`, `to_release`, `to_clear` and `to_store` are written in TAS. `to_release` calls `to_dead(id obj)` when the count reaches 0 or −1. Only an object with the low trit set searches the table of weak references.

The count stays 0 while `dealloc` runs, and `to_retain` and `to_release` ignore a count that is not positive. So a `dealloc` MAY store `self` in a variable or pass it on. Before, the release that followed freed the object a second time. A weak reference made to an object that is being freed is `nil`.

### 3. Local variables stay in registers

The C releases a local variable at the end of its scope with `to_release(x)`, without its address. A new value is stored with `x = to_swap(value, x)`, where `id to_swap(id owned, id old)` releases `old` and returns `owned`. Instance variables and global variables still use `to_clear` and `to_store`.

### 4. Sizes and counts are 32 bits or words

- In `struct TOClass`, `instance_size`, `method_count`, `cache`, `cache_size`, `ivar_base` and `ivar_size` are `__tword`, and `cache_used` is new, at the end. So is `length` in `struct TOString`, and `method_count` in `struct TOExtension`.
- In the Foundation and `System`, lengths, counts and indices are `int` instead of `long`: `length()`, `count()`, `at(_:)`, `octet(at:)`, `substring(from:to:)`, `padded(toWidth:)`, `read(max:)`. An object never has more than 2³¹ trytes ([ADR-0050](0050-32-bit-sizes.md)). `hash()`, `longValue`, and the sizes and times of files stay `long`.

### 5. Better code from `tricc`

None of this changes what a program means:

- a constant offset goes into the load or store that uses it, an object on the stack is reached from `sp`, and a call through the known address of a function is a direct call;
- a value is computed in the register that will pass it, and the address of a symbol is loaded next to its use;
- a function has one epilogue, which later returns jump to;
- the test of a loop is repeated at its end, in place of a jump back.

### 6. The kernel

`signal_deliver` and `interrupted` return at once when no signal is pending, and `memmove_t` copies eight words at a time.

## Alternatives considered

### A cache at each call

The plan of this step had a `struct { Class cls; IMP imp; }` for each message in the source, tested before `to_msgSend`. A hit would take about 10 instructions instead of 16. But each message would need 16 trytes of data and several instructions more, and `sh` has 900. Programs would grow, and every `execve` pays for that. With the search in TAS the gain of a cache at each call is small.

### `isa` as a word

It would take one instruction to load instead of four. A static initializer cannot hold an address cast to `__tword` in Tri-C, and C programs that use `isa` would need casts. It is left for later.

### A field for the weak references

There is room for one in the header. A second field would have to be loaded and tested at each release; the count is there already.

## Consequences

- C code that reads `refcount` or calls `to_lookup_super` must change. Only the runtime did.
- A method that returned a `length()` or `count()` to C with `%ld` must use `%d`.
- `msgsend.s` knows three offsets of the structures. `os/tests/objc/runtime.c` prints them, and the test compares them.
- `os/tests/objc/counts.to` uses `self` in a `dealloc`, makes a weak reference there, and fills a cache past its first size.
- `os/tests/measure.rs` has three tools, ignored by default: the instructions of a few sessions, the size of each program with what `sh` is made of, and a profile that tells user functions apart by program. `tld --map FILE` writes the same map of sizes for any link.

## Measurements

Instructions, beyond those of booting and exiting, except in the first row:

| Session | M12a | M12e | Now |
|---|---:|---:|---:|
| boot and exit | 5 379 606 | 5 306 712 | 2 364 305 |
| an empty line in `sh` | 155 879 | 144 754 | 31 164 |
| `ls /bin \| wc -l` | 7 231 113 | 6 821 701 | 2 379 160 |
| `ls -l /bin` | 10 089 769 | 8 720 159 | 3 554 484 |
| `sort` a file | 15 846 529 | 13 416 915 | 5 216 741 |
| `for` with ten `echo` | 16 823 215 | 15 580 460 | 6 855 498 |

Trytes of `.text` with `.rodata`, and of `.data`:

| Program | M12e | Now |
|---|---:|---:|
| `true` | 759 + 34 | 651 + 34 |
| `cat` | 23 264 + 2 292 | 16 808 + 1 941 |
| `ls` | 35 285 + 4 194 | 24 509 + 3 585 |
| `edit` | 53 887 + 4 362 | 37 783 + 3 711 |
| `sh` | 128 042 + 14 724 | 77 370 + 12 993 |
| the 39 programs of `/bin` | 969 343 + 98 908 | 683 019 + 84 687 |

The target of M12 was 25% less. `sh` is 37% smaller and all programs together 28%, without shared libraries.
