# tobjc

**Status:** Draft. Decided in [ADR-0030](../docs/adr/0030-triune-objective-c.md) and [ADR-0031](../docs/adr/0031-tobjc-runtime-abi.md).

`tobjc` compiles Triune Objective-C (TObjC) to Tri-C, which `tricc` compiles. This crate also holds `libtobjc`, the runtime that every TObjC program is linked with. The language is defined in [language.md](language.md).

| Path | Contents |
|------|----------|
| [language.md](language.md) | the language (normative) |
| [runtime/tobjc.h](runtime/tobjc.h) | the runtime's types and functions, included by the generated C |
| [runtime/msgsend.s](runtime/msgsend.s) | `to_msgSend` and `to_msgSendSuper`, trampolines in TAS |
| [runtime/runtime.c](runtime/runtime.c) | lookup with a cache per class, allocation, reference counts |
| [runtime/foundation.c](runtime/foundation.c) | `TOObject` and `TOString`, written by hand in the form the compiler emits |
| [src/lib.rs](src/lib.rs) | the crate: the runtime's files, and the program module that defines the selectors |

The crate knows nothing of the operating system. [`tos`](../os/README.md) compiles the runtime with `tricc`, against the C library of Triune OS, and links programs with it.

## The runtime

A message is a call of `to_msgSend`, cast to the type of the method:

```c
((long (*)(id, SEL))to_msgSend)(dog, TO_sel_legs);
```

1. `to_msgSend` returns 0 at once if the receiver is `nil`.
2. Otherwise it saves the argument registers, asks `to_lookup` for the implementation and jumps to it. The implementation receives the caller's arguments, stack arguments included.
3. `to_lookup` searches the class's cache, then its methods and its superclasses'.
4. A selector that no class implements ends the program with `abort`, after a message on standard error.

Selectors are unique strings. Every module refers to them as `TO_sel_…` symbols, and one generated module, the **program module**, defines each one once ([ADR-0031](../docs/adr/0031-tobjc-runtime-abi.md#selectors)).

## Tests

[`os/tests/objc.rs`](../os/tests/objc.rs) boots Triune OS with C programs that use the runtime, written by hand in the form the compiler emits. The programs are in [`os/tests/objc/`](../os/tests/objc/), and the cases they cover are:

- messages to `nil`;
- inheritance, `super` and class methods;
- 64-bit results and stack arguments through the trampoline;
- `respondsTo:` and `description`;
- reference counts and `dealloc`;
- immortal literals;
- the abort on an unknown selector.
