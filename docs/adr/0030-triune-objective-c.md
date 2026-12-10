# ADR-0030: Add Triune Objective-C, compiled to Tri-C, as milestone M5, starting from a small core

- **Status:** Proposed
- **Date:** 2026-12-09
- **Affects:** the roadmap, a new `tobjc/` crate, a runtime library for Triune OS programs

## Context

The project owner wrote an external draft, *Triune Objective-C (TObjC) Language & Runtime Specification v1.2*, for an object-oriented language on TRIUNE. It keeps Objective-C's message passing through a runtime function, `to_msgSend`, and adds:

- one file per module instead of headers;
- non-null references by default;
- erased generics;
- a dot-call syntax next to the bracket syntax;
- compile-time reference counting (ARC);
- ternary control flow: `branch` on a `trit`, `<=>`, and Kleene operators on `tribool`;
- errors with `throws`, closures, actors and `async`/`await`.

The compiler would emit Tri-C, which `tricc` compiles. The owner asked how to implement it and for a plan.

Compared with the repository, the draft is sound in its lowering. It respects Tri-C's restrictions: no unions, no bit-fields, no floating point, no designated initializers, no compound literals. It builds on what exists: `CMP` and `B3` ([ADR-0022](0022-tricc-design.md)), the helpers of `rt.s`, and `LR.W`/`SC.W` ([ADR-0024](0024-virtual-memory-and-atomics.md)). Some of its assumptions do not hold:

1. **Target.** The draft targets program images run in the minimal environment, through `rt.s`. Programs now run on Triune OS as executables ([ADR-0027](0027-executable-format.md)), with the C library of `os/user/lib` ([ADR-0028](0028-triune-os-kernel.md)). `rt.s` has no `__open` or `__close`.
2. **`to_msgSend` cannot be written in Tri-C.** C cannot forward a variable argument list to another function.
3. **Two features need support that does not exist.** These are static constructors that register classes at startup, and unique selectors across modules. `tld` has no `.init_array` and does not merge equal strings.
4. **`bool` versus `tribool`.** The draft gives `false` the value −1 "or 0 per C ABI". In Tri-C, `_Bool` holds 0 or 1. The literals `true` and `false` also name `tribool` values, so one rule is needed.
5. **Concurrency.** Actors, `async`/`await`, run loops and thread-local storage have nothing to rest on: Triune OS has one thread per process and no run loop.
6. **Errors.** Typed errors such as `IOError.notFound(path:)` need enumerations with payloads and pattern matching, which the draft does not define.
7. **Size.** The draft describes a language of Swift's size. Built at once, nothing would run for a long time.

## Decision

### The language and its compiler

- TObjC is added to the project as **milestone M5**.
- Its compiler, `tobjc`, is a crate of the Cargo workspace, written in Rust with the standard library only ([ADR-0011](0011-rust-monorepo-and-code-license.md)).
- It translates a `.to` module to **Tri-C source**, which `tricc` compiles. A reader can inspect each step: TObjC, C, assembly, executable.
- The language definition lives in `tobjc/`, outside `spec/`, as `os/interface.md` does for the OS. `spec/` stays the definition of the architecture.

### Target

TObjC programs are **Triune OS executables**:

- They are linked with `tld --exec`.
- They are linked against the C library of `os/user/lib` and a runtime library, `libtobjc`.
- Tests run them in TVM booted into Triune OS, as the `tos` tests do.

The `tobjc` crate knows nothing of the OS: it turns `.to` modules into C and holds the sources of `libtobjc`. The `tos` crate depends on `tobjc` and builds TObjC programs as it builds C ones, so the dependency runs one way.

### Booleans

The owner settled item 4:

| Type | In Tri-C | Values |
|------|----------|--------|
| `bool` | `_Bool` | `false` = 0, `true` = 1 |
| `tribool` | `__trit` | `false` = −1, `unknown` = 0, `true` = +1 |

- `true` and `false` are `bool` values.
- Converted to `tribool`, they become +1 and −1.
- `unknown` exists only as a `tribool`.
- `bool` passes to and from C unchanged.

### Selectors

The draft names one method two ways: `resize(width:height:animated:)` lowers to `resize:height:animated:`, yet it is called as `[window resizeWithWidth:800 height:600 animated:true]`. The owner chose **Swift's rule**:

- The first label joins the base name after `With`, with its first letter in upper case: `resize(width:height:animated:)` is `resizeWithWidth:height:animated:`.
- A first parameter without a label (`_`) adds only a colon: `add(_ item:)` is `add:`.
- A method without parameters is its base name: `count()` is `count`.

Both call syntaxes name the same selector.

### The runtime is written and tested before the compiler

`libtobjc` is written in Tri-C, except for `to_msgSend` and `to_msgSendSuper`. Those two are **trampolines in TAS**:

1. They look up the implementation for the receiver's class and selector, through a cache, then through the superclass chain.
2. They jump to it with `a0`–`a5` and the stack untouched.
3. A `nil` receiver returns 0.

This is how Objective-C runtimes do it. The first tests are C programs written by hand in the form the compiler will emit. They settle the ABI before code generation depends on it.

### Registration without changing `tld`

- Each module emits its classes as static tables, complete at link time, so a class needs no registration.
- When it links a program, the `tobjc` driver generates one more module. It holds the program's selectors, merged so that equal selectors are one address, and the list of extensions that add methods to classes of other modules.
- The runtime attaches those extensions the first time a lookup misses its cache, before any method is found.
- `tld` and the object format stay as they are.

[ADR-0031](0031-tobjc-runtime-abi.md) gives the details.

### Reference counts

A Triune OS process has one thread, so in this version `to_retain` and `to_release` change the count with plain loads and stores. They will use `LR.W`/`SC.W` when processes have threads.

### Scope of the first version

M5 is built in phases. Each ends with a demonstration in TVM:

| Phase | Content |
|-------|---------|
| F0 | This ADR; [ADR-0031](0031-tobjc-runtime-abi.md), the runtime ABI: the object header, the class structure, the trampolines, the generated tables; the language definition, `tobjc/language.md` |
| F1 | `libtobjc` and the trampolines, tested with hand-written C |
| F2 | `tobjc` core: classes, properties, methods, both call syntaxes, `self`, `super`, `nil`, string literals; manual retain and release |
| F3 | Static types, nullability (`?`, `??`, `guard let`), protocols, extensions with default methods, modules and `.toi` interfaces, name mangling, visibility |
| F4 | ARC: inserted retain and release, `autoreleasepool`, zeroing `weak`, `unowned` |
| F5 | `branch`, `<=>`, `tribool` and its operators; boxed and collection literals; `TOString`, `TONumber`, `TOArray`, `TODictionary`; erased generics |

F0 to F5 form the first version. These features are left out until they have ADRs of their own:

- `throws`, `do`/`catch` and `defer`, which need the enumerations of item 6;
- closures;
- actors and `async`/`await`, which need a decision about threads in Triune OS first.

## Alternatives considered

### Build TObjC into `tricc`

`tricc` could take TObjC as a front end and share its IR, without C in between. That would be faster to compile and would keep better source locations. It was not chosen for three reasons:

- Emitting C keeps `tricc` the size it is.
- It lets the generated code be read, which suits a teaching project.
- It follows the draft's own design.

### Take the whole draft at once

This was rejected for item 7: a working core with tests teaches more than a large design that does not run yet.

### Add `.init_array` and string merging to `tld`

This would change the object format ([ADR-0017](0017-object-format.md), [ADR-0021](0021-text-objects-and-fixed-layout.md)) for one client. Generated tables give the same result in the driver. The change can be revisited if C programs come to need constructors.

### Target the minimal environment

It has no files, and its programs cannot be started from the shell. Triune OS is where programs run now.

## Consequences

- The plan has a first milestone that is reachable: an object-oriented program, with reference counting and ternary control flow, run from Triune OS's shell.
- The runtime ABI is tested before the compiler depends on it. Its details need the second ADR in F0.
- The draft's language is cut down for the first version: no errors, closures or concurrency. Programs that need them must wait.
- Generated C goes through `tricc`, so TObjC inherits its limits: no floating point, `va_arg` for scalars only, `B3`'s reach handled by `tricc`.
- The language definition must be written in the repository from the external draft, corrected for items 1 to 6.
