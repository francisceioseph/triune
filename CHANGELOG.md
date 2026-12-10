# Changelog

All notable changes to the TRIUNE specification are recorded here.
The format follows [Keep a Changelog](https://keepachangelog.com/en/1.1.0/). The specification is versioned as described in [spec/README.md](spec/README.md#versioning).

## [Unreleased]

### Added

- Repository structure, contribution guide and license (CC BY 4.0).
- Foundations: balanced ternary arithmetic, ternary logic, history of ternary computing.
- Spec drafts: conventions, data types, programmer model, memory model, instruction encoding.
- ADR-0001 (balanced ternary), ADR-0002 (tryte and word size), ADR-0003 (POSIX and binary interoperability), ADR-0004 (emulator value representation).
- `scripts/check.py`: verifies numeric examples and Markdown links.
- `AGENTS.md` and `CLAUDE.md`: instructions for AI coding agents.
- Spec chapter 5 draft: base instruction set, opcode map, exceptions, pseudo-instructions and a worked example.
- ADR-0005 (opcode map and strict decoding), ADR-0006 (division rounding modes), ADR-0007 (signed shift amount).
- Spec chapter 6 draft: binary interoperability extension "B", with width-free binary logic and shifts, wrapping, binary multiplication, octet loads and stores, the *invalid-octet* exception and a worked example.
- ADR-0008 (octet-per-tryte binary storage), ADR-0009 (width-free binary operations), ADR-0010 (64-bit values as 32-bit pairs).
- Spec chapter 9 draft, minimal environment only: memory map, reset state, environment calls (`exit`, `write`, `read`) and the text program image format.
- Spec chapters 3, 5 and 6: *instruction-access-fault*, *load-access-fault* and *store-access-fault* exceptions.
- ADR-0011 (Rust, monorepo, code license), ADR-0012 (access faults), ADR-0013 (minimal TVM environment).
- Code licenses: source code is MIT OR Apache-2.0; documents stay CC BY 4.0. `LICENSE` explains the split.
- Cargo workspace with two crates. `tisa`: balanced-ternary values, notation, registers, the opcode map, instruction encoding and strict decoding, and the semantics of the base set and extension "B". `tvm`: memory, exceptions, the hart, the minimal environment's `ECALL` services, the image loader and the `tvm` command. Tests check the specification's tables and run its worked examples (§5.12, §6.13, §9.5) end to end.
- CI workflow: `scripts/check.py`, `cargo fmt`, `cargo clippy` and `cargo test`.
- Spec chapter 10 draft: the assembly language (lines, labels, operands, `%hi`/`%lo`, the `LI` and `LA` pseudo-instructions, directives, assembly rules). ADR-0014 (GNU-style assembly language with instruction-relative branch offsets).
- `tas` crate: the TAS assembler and disassembler, with `hello.s` (which assembles to exactly the image of §9.5) and a recursive Fibonacci example.
- `tref` crate: a reference model of the base instruction set that computes trit by trit, and a differential test that compares it with TVM on random instructions.
- `conformance/`: self-checking assembly programs for every base instruction and every exception of §5.10, run on TVM and the reference model in lockstep.
- Spec chapter 12 draft: the `TRIUNE-OBJECT 1` text format, relocation kinds and the fixed link layout. ADR-0020 (assembly sections, expressions, constants, macros and inclusion) and ADR-0021 (text objects and fixed layout).
- `tisa::object`: reads and writes objects and applies relocations. `tld` crate: the TLD linker. `tas/examples/linked`: a two-file program.
- Spec chapter 11 draft: the C ABI of Tri-C (LP64 data model, pointers as 8 octets, structure layout, registers, calling convention, stack).
- ADR-0015 (C data model), ADR-0016 (C calling convention), ADR-0017 (object format), ADR-0018 (the `tricc` compiler).
- Spec §11.7: Tri-C extensions (ternary literals and operators, conversions, built-in functions, predefined macros). ADR-0019 (operators and literals for the ternary types, explicit casts between binary and ternary, `__builtin_t*` functions).
- ADR-0022 (design of `tricc`: SSA IR built from the AST, linear-scan allocation, a `cc`-like driver, a hand-written runtime and freestanding headers; variadic functions in the first version). Spec §11.7: the `__builtin_va_*` built-ins.
- `tricc` crate: the Tri-C compiler of ADR-0022 (preprocessor, parser and semantic analysis, SSA IR with constant folding, copy propagation and dead-code elimination, linear-scan register allocation, a `cc`-like driver), its runtime in TAS (`crt0.s`, `rt.s`) and freestanding headers. `tricc/examples/demo.c`, the M2 demo, compiles and runs on TVM.
- Spec chapter 7 draft: privilege modes U, S and M, CSRs with numbers that code their mode and access, trap causes (negative for interrupts), delegation, interrupts, `CSRRW`, `CSRRS`, `CSRRC`, `SRET`, `MRET` and `WFI`. ADR-0023. TVM implements it; `tas` assembles the new instructions and the `CSRR`, `CSRW`, `CSRS` and `CSRC` pseudo-instructions; `conformance/privileged/` tests it on TVM.
- Spec chapter 8 draft: pages of 3⁷ trytes, `satp`, three levels of page tables, permissions with `SUM` and `MXR`, accessed and dirty flags kept by software, page faults (codes 14 to 16), `SFENCE.VMA`, and the atomic accesses `LR.W` and `SC.W`. ADR-0024. TVM translates addresses and implements the new instructions; `tas` assembles them; the reference model covers `LR.W` and `SC.W`; `conformance/atomic.s` and `conformance/privileged/paging.s` test them.
- Spec chapter 9: the full platform, next to the minimal environment: memory map with devices in negative physical pages, a console, a timer with `TIME` and `TIMECMP`, a power controller, reset and loading of firmware and kernel, the state in which firmware starts the kernel, and the firmware services `exit`, `putchar`, `getchar`, `set_timer` and `time`. ADR-0025. TVM runs the full platform with `--firmware`; `firmware/` holds the firmware in TAS; `conformance/platform/` tests the devices and the services. Spec §12.4: the linker takes an origin for `.text`, which `tas` and `tld` accept as `--text`.
- The M3 demo, `firmware/examples/monitor.s`: a monitor in mode S that runs three processes in mode U, each in its own address space, with preemption on timer interrupts, `write` and `exit` system calls, and a process stopped by a page fault.
- Spec chapter 9: an interrupt controller with level-triggered sources that raises S external, the console as interrupt source 1, and a disk that moves blocks of one page to and from RAM by DMA, as source 2; the disk image format. Spec §7.6: the platform may hold `mip` trit 5. ADR-0026. TVM implements them, reads standard input on a host thread and takes a disk with `--disk`; `conformance/platform/interrupts.s` and `disk.s` test them; `firmware/examples/echo.s` sleeps until the console interrupts.
- Spec §12.6: TRIUNE executables, the programs Triune OS loads: a header of 8 words and two segments, written as tryte pairs, with `.data` on a page of its own. ADR-0027. `tisa::exec` reads and writes them; `tld --exec` links them. `tricc` keeps every load, so accesses through `volatile` pointers all reach memory.
- Triune OS ([os/](os/README.md)): a monolithic kernel in Tri-C with processes, `fork`, `execve`, `wait4`, a round-robin scheduler on the timer, page tables with the kernel in every address space, a console with a line discipline, pipes, and a file system of words in the style of MINIX and Unix v6 on the disk; a C library, `init`, a shell and core utilities; `tos`, the crate that builds them and the disk image with its `mkfs`. ADR-0028 (kernel and system interface, with Linux's system call numbers) and ADR-0029 (file system). `os/interface.md` is the OS's normative interface and `os/posix.md` its coverage of POSIX. Spec §11.7: a pointer casts to and from `__tword`. The M4 demo: Triune OS boots to a shell prompt.
- TVM: a TLB (spec §8.10 note), and checks of interrupts with bit masks: with the faster arithmetic of tisa, Triune OS runs about five times faster than without them.
- ADR-0030 (proposed): Triune Objective-C as milestone M5, compiled to Tri-C for Triune OS programs, starting from a small core; `bool` is C's `_Bool` and selectors follow Swift's rule. ADR-0031 (proposed): the TObjC runtime ABI. `tobjc/language.md`: the language definition, marking the phase of each feature.
- `tobjc`, the crate of Triune Objective-C, with its runtime `libtobjc`: `to_msgSend` and `to_msgSendSuper` as trampolines in TAS, lookup with a cache per class, reference counts, and the Foundation classes `TOObject` and `TOString`. `tos::objc_c_program` links C programs with it; tests run them on Triune OS.
- `tobjc`, the compiler of Triune Objective-C to Tri-C, phase F2 of M5: modules, classes with properties, initializers, instance and class methods, `super`, messages in both spellings, string literals and manual reference counts. `tos` builds `os/user/bin/NAME.to` as `/bin/NAME`; `zoo`, the demo, runs from the shell.
- ADR-0032 (proposed): TObjC modules share text interfaces (`.toi`), and extensions, protocols and non-null types are checked at compile time. `tobjc`, phase F3a of M5: `import`, interfaces, `public` and `internal`, and extensions, of classes of the same or another module. `tos` compiles the library modules of `os/user/lib/to/` and links programs with those they import; `shapes`, a demo in two modules, runs from the shell.
- `tobjc`, phase F3b of M5: protocols, with optional methods, inheritance, protocol types and default methods in `extension P { … }`, copied into the classes that adopt them, from the same module or another.
- `tobjc`, phase F3c of M5: non-null object types, `T?`, `??`, `?.` and `guard let`, and class and protocol types checked where values are stored. `C(args)` aborts through the new `to_created` of `libtobjc` if memory runs out. F2 code that stores `nil` declares its variables `T?`; `zoo` does.
- ADR-0032, after review: a message to a `T?` is written with `?.` in every spelling, brackets included; `#selector(m(a:))` gives a `SEL`; and instance variables are laid out at run time, after the superclass's, so interfaces no longer list them. ADR-0031's class structure gains `ivar_base` and `ivar_size`.
- ADR-0033 (proposed): Triune OS's userland in TObjC, over a system layer of classes, after M5's ARC and Foundation; kernel, C library, `init` and `sh` stay in C. The roadmap gains milestone M6.
- ADR-0034 (proposed): ARC for TObjC, phase F4 of M5. Object results are owned (+1) and released by the caller, as in Swift; there are no autorelease pools, so `autoreleasepool` moves to *Later*. `weak` uses a side table in the runtime; `unowned` is not counted. ADR-0035 (proposed): phase F5 of M5. `branch`, `<=>` and the `tribool` operators lowered to `switch` and the `__builtin_t*` functions; `TONumber`, `TOArray` and `TODictionary` written in TObjC, in a `Foundation` module every module imports implicitly; number and collection literals; generics for the collections only.
- `tobjc`, phase F4a of M5: ARC for strong references. Results are owned and released at the end of the statement; stores go through the new `to_store` of `libtobjc`, and strong locals and instance variables are released with `to_clear` when their scope or object ends. Sending `retain`, `release`, `autorelease`, `dealloc` or `alloc` is an error. `zoo` and `shapes` no longer count by hand, and `zoo` ends with `0 objects alive`, from the new `to_live_objects`.
- `tobjc`, phase F4b of M5: `weak` and `unowned` properties, fields and local variables. `libtobjc` keeps a side table of weak references and sets them to `nil` before an object's `dealloc`, through the new `to_weak_store` and `to_weak_load`. A field may now hold an instance of its own class. `zoo` breaks a cycle between a keeper and an animal with `weak`.
- `tobjc`, phase F5a of M5: `tribool`, apart from `trit`, and `unknown`; the operators `<=>`, `&&&`, `|||` and `~~~`; and `branch`, with exactly one case for each of the three values, lowered to a `switch` that `tricc` compiles to `B3`. A `bool` stored into a `tribool` becomes 1 or −1. `zoo` compares legs with `<=>` and `branch`, and uses Kleene AND.
- `tobjc`, phase F5b of M5: the Foundation module, `tobjc/runtime/Foundation.to`, written in TObjC: `TONumber`, `TOArray` and `TODictionary`, and extensions of `TOObject` and `TOString` with `isEqual:`, `hash`, `appending(_:)` and `components(separatedBy:)`. Every module imports it implicitly, and `tos` links it into `libtobjc`. The literals `#42`, `#(e)`, `[a, b]`, `["k": v]`, `[]` and `[:]`, through the new `to_array_literal` and `to_dictionary_literal`. `id *` is a type, for storage that ARC does not count. `zoo` keeps its animals in an array and their legs in a dictionary.

### Changed

- Spec chapters 3, 5, 7 and 10 for chapter 8: chapter 3 closes the questions of page size and atomics and makes the sign split of addresses a kernel convention; chapter 5 assigns class 8 to atomic accesses; chapter 7 adds `satp`, `SUM`, `MXR`, the page-fault codes and delegable `medeleg` trits 14 to 16.
- Spec chapter 9: the minimal environment runs its program in mode M, services only `ECALL` from M, and delivers every other trap through `xtvec`, stopping as before while `xtvec` is 0. Chapters 2, 5 and 10 point to chapter 7. Roadmap: the interrupt controller and the block device move to M4.
- Triune OS C library: `malloc` aligns the start of the heap to 24, as spec §11.6 requires; a `__tword` stored in allocated memory could fault before.
- README: the zero register is `r0`, as in chapter 2, not `x0`.
- `AGENTS.md`: a *Build and test* section replaces *When code arrives*.
- The `TRIUNE-IMAGE 1` parser moves from `tvm` to `tisa::image`, which can also write images; `tvm::image` keeps the loader.

- Spec chapter 4: the instruction list moves to chapter 5; doubleword loads and stores (`LD`/`SD`) are dropped from the base set; the `DIV` rounding question is resolved by ADR-0006.
- Spec chapter 1, §1.5, and ADR-0003: binary data is stored as one octet per tryte rather than in the smallest ternary container (ADR-0008), and 64-bit values are pairs of 32-bit halves rather than doublewords (ADR-0010).
- Spec chapter 3, §3.3: the misalignment exceptions are named as in chapter 5.
- ADR-0015 to ADR-0019 are accepted.
- ADR-0028 (Triune OS kernel), ADR-0029 (its file system) and ADR-0030 (Triune Objective-C) are accepted.
- ADR-0032 (TObjC modules, interfaces and types) is accepted.
- Spec chapter 10: sections, `.global`, expressions with absolute and relocatable values, `.equ`, character literals, `.align n`, `.o64`, macros and `.include` (ADR-0020). `.org` sets an offset in the current section, and `LA` of an absolute value loads it with `LUI`/`ADDI`.
- `tas`: writes objects with `-c`; an image is the object linked alone. The disassembler places segments with section offsets.
- Open questions reviewed. Spec §1.6 closes the heptavintimal digit set as final and drops 16-bit packing (ruled out by ADR-0008). §11.7 keeps the `__tword` alignment deviation (ADR-0015). §6.14 waits for measurements from `tricc`. §10.10 is planned for M2. §3.5, §4.8 and §9.6 are deferred.
- Spec §2.3 points to chapter 11 for the calling convention, and §6.14 no longer lists the size of C pointers, settled by ADR-0015.
- ADR-0002 to ADR-0010, ADR-0012 and ADR-0013 are accepted. ADR-0002 now reserves the doubleword for multiply-high results, in line with ADR-0010.
- Spec chapter 5: opcode classes `6`/`U` and `7`/`S` are assigned to extension "B". The extension's shifts are one signed-amount `BSH` instead of the `BSHL`/`BSHR` pair listed earlier.
