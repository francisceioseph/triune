# tobjc

**Status:** Draft. Decided in [ADR-0030](../docs/adr/0030-triune-objective-c.md), [ADR-0031](../docs/adr/0031-tobjc-runtime-abi.md), [ADR-0032](../docs/adr/0032-tobjc-modules-and-types.md), [ADR-0034](../docs/adr/0034-tobjc-arc.md) (ARC) and [ADR-0035](../docs/adr/0035-tobjc-ternary-control-and-foundation.md) (ternary control flow, Foundation, generics).

`tobjc` compiles Triune Objective-C (TObjC) to Tri-C, which `tricc` compiles. This crate also holds `libtobjc`, the runtime that every TObjC program is linked with. The language is defined in [language.md](language.md).

| Path | Contents |
|------|----------|
| [language.md](language.md) | the language (normative) |
| [runtime/tobjc.h](runtime/tobjc.h) | the runtime's types and functions, included by the generated C |
| [runtime/msgsend.s](runtime/msgsend.s) | `to_msgSend` and `to_msgSendSuper`, which find the method in the class's cache and jump to it; `to_retain`, `to_release`, `to_store`, `to_clear` and `to_swap`, in TAS ([ADR-0053](../docs/adr/0053-faster-tobjc-runtime.md)) |
| [runtime/runtime.c](runtime/runtime.c) | the search of classes and the caches it fills, allocation, closures, the side table of weak references, literals and errors |
| [runtime/tasks.c](runtime/tasks.c) | tasks, on a thread each, and the turns of actors |
| [runtime/foundation.c](runtime/foundation.c) | `TOObject` and `TOString`, written by hand in the form the compiler emits |
| [src/lib.rs](src/lib.rs) | the crate: the runtime's files, and the program module that defines the selectors |

The crate knows nothing of the operating system. [`tos`](../os/README.md) compiles the runtime with `tricc`, against the C library of Triune OS, and links programs with it.

## The compiler

`tobjc` reads a module in five passes:

| Module | Pass |
|--------|------|
| [src/lex.rs](src/lex.rs) | tokens; literals keep their source text, which the C repeats |
| [src/interface.rs](src/interface.rs) | reads the interfaces of the modules it imports, and writes the module's own |
| [src/parse.rs](src/parse.rs) | the syntax tree of [src/ast.rs](src/ast.rs) |
| [src/classes.rs](src/classes.rs) | the classes the compiler knows, their methods' types, and the rule that names selectors |
| [src/lower.rs](src/lower.rs) | checks the module and writes the C |

**Statements and expressions are C's**, with messages added. A statement begins a declaration when it starts with a type. A type is:

- a keyword of a type;
- a class name;
- an identifier followed by a name (`size_t n`);
- an identifier followed by stars and a name (`FILE *f =`).

**Types are checked where values are stored** ([ADR-0032](../docs/adr/0032-tobjc-modules-and-types.md#5-non-null-types)): `nil` or a `T?` cannot go into a `T`, and a class or protocol type takes only its subclasses or adopters. `a ?? b` uses a temporary per use, `TO_tmp_<n>`, declared at the start of the function, and `guard let` becomes a declaration and an `if`.

**The compiler counts references (ARC)** ([ADR-0034](../docs/adr/0034-tobjc-arc.md)). Every object a message or a TObjC function returns is owned by the caller, except from the `init` family, which returns its receiver. The C shows each step:

- an owned value used as a receiver or an argument goes into a temporary, `TO_tmp_<n>`, which `to_release` releases at the end of the statement; in a condition, through the comma operator and `TO_cond`;
- a result that is not used is passed to `to_release`;
- storing into a strong instance or global variable goes through `to_store`, which releases the old value, and into a local one through `x = to_swap(value, x)`, so that `x` needs no address and stays in a register; a borrowed value is retained first;
- a strong local is released with `to_release` at the end of its scope, and by `break`, `continue` and `return`, which keeps the result in `TO_ret` meanwhile;
- getters return `to_retain(ivar)`, and `dealloc`, written or synthesized, releases the class's own strong instance variables before `[super dealloc]`;
- a `weak` variable is stored with `to_weak_store`, read with `to_weak_load`, which retains, and unregistered with `to_weak_store(&x, 0)` when its scope or object ends; an `unowned` one is a plain `id`.

**Ternary control flow** ([ADR-0035](../docs/adr/0035-tobjc-ternary-control-and-foundation.md#1-ternary-control-flow)). A `tribool` is a `__trit`; a `bool` stored into one becomes `(b ? 1 : -1)`. `&&&` and `|||` are `__builtin_tmin` and `__builtin_tmax`. `a <=> b` keeps its operands in `TO_l_<n>` and `TO_r_<n>`, of their own type, and gives `(TO_l > TO_r) - (TO_l < TO_r)` cast to `__trit`. `branch` is a `switch` on its value as a word, with one block and a `break` per case.

**The Foundation is written in TObjC** ([ADR-0035](../docs/adr/0035-tobjc-ternary-control-and-foundation.md#2-the-foundation-written-in-tobjc)). [`runtime/Foundation.to`](runtime/Foundation.to) declares `TONumber`, `TOArray`, `TODictionary` and extensions of `TOObject` and `TOString`. `tobjc::foundation()` compiles it once; every other module reads its interface as if it imported it, and `tos` links its C into `libtobjc`. Literals call `to_array_literal` and `to_dictionary_literal` of the runtime, and `#e` creates a `TONumber`.

**The collections are generic, and erased** ([ADR-0035](../docs/adr/0035-tobjc-ternary-control-and-foundation.md#4-generics-for-the-collections-only)). `Type::Obj` carries the type arguments, as in `TOArray<Animal>`, and `Type::Param` a parameter such as `Element` inside the class. A message substitutes the receiver's arguments into the method's signature; everything is `id` in C, so the generated code does not change.

**Every object is an `id` in the C**, `self` included. A class's own instance variables are a structure, `struct M_C_ivars`, which the runtime places in an instance after its superclass's. A method reaches them at the class's `ivar_base`: `((struct Zoo_Animal_ivars *)((char *)self + TO_cls_Zoo_Animal.ivar_base))->_name`. So a library module can change its classes' instance variables without breaking the subclasses that other modules declare ([ADR-0032](../docs/adr/0032-tobjc-modules-and-types.md#1-interfaces)).

**A message is lowered from the receiver's static type.**

1. The compiler finds the method's type from that static type.
2. It casts `to_msgSend` to the method's type and calls it:

   ```c
   ((void (*)(id, SEL, id))to_msgSend)(snail, TO_sel_setName_, ((id)&TO_str_Zoo_6));
   ```

3. When the receiver is an `id`, the method is looked for in every class the compiler knows, and it must have one type.

**Errors travel in a slot of the runtime** ([ADR-0037](../docs/adr/0037-tobjc-errors-and-defer.md#6-lowering-a-slot-of-the-runtime)). `throw e` is `to_throw(e)` and a return of zero. A `try` begins a statement: its call goes into a temporary, and `to_error` is tested before the statement goes on. On an error, the C releases the statement's temporaries, runs the exits of the scopes it leaves, `defer` bodies included, and jumps to the clauses of the innermost `do`, or returns zero:

```c
TO_tmp_1 = ((id (*)(id, SEL, id))to_msgSend)(((id)&TO_cls_System_TOFile), TO_sel_reading_, name);
if (to_error)
{
    goto TO_catch_0;
}
id f = TO_tmp_1;
```

A `defer` body may catch errors of its own, so when one runs on the way, the error waits in `TO_thrown`, between `to_caught()` and `to_throw()`; `to_dead` does the same around `dealloc`.

A `do` ends with `goto TO_done_<n>`, then the label `TO_catch_<n>`, where `to_caught()` takes the error and `to_is_kind` chooses the `catch`. In a `defer`, whose body the C repeats at each exit, each copy adds a number of its own to the labels.

**A closure is an object with its captures** ([ADR-0052](../docs/adr/0052-tobjc-closures.md)). Closure *n* of module `M` gives `struct TO_cl_M_n`, a `struct TOClosure` followed by the captures; `TO_cl_M_n_fn`, its body, whose first parameter is the closure; `TO_cl_M_n_new`, which makes one; and `TO_cl_M_n_drop`, which releases the captures. The body reads a capture as `TO_e->x`. The compiler lowers the body first, and captures the names it used.

**Modules import each other's interfaces** ([ADR-0032](../docs/adr/0032-tobjc-modules-and-types.md#1-interfaces)). When it compiles module `M`, `tobjc` also writes `M.toi`, the interface: `M`'s public declarations, in the language itself, with methods declared without bodies. A public class lists only its public properties. `import M;` reads `M.toi`, then the interfaces that `M.toi` imports.

**A protocol exists only at compile time.** The compiler checks that each class that adopts it has its methods, and copies into the class the default methods of `extension P { … }` it lacks. An interface repeats those defaults with their bodies, so that a class of another module can adopt the protocol.

**An extension of another module's class** becomes a `struct TOExtension`. The compiler reports it to the driver, the program module lists it, and `start.s` gives the list to the runtime before `main` runs ([ADR-0083](../docs/adr/0083-shared-libraries.md)).

`tobjc FILE.to -o FILE.c -i FILE.toi -I DIR` writes the C and the interface, and reads imported interfaces from the module's directory and `DIR`.

[`tos`](../os/README.md) builds the programs:

1. It compiles each library module `os/user/lib/to/M.to` after those it imports.
2. It links the shared libraries: `libtobjc` holds the runtime, the Foundation and `System`, `libtisa` those about the machine itself, and `libkit` every other module, each with the selectors that those before it lack.
3. It builds each `os/user/bin/NAME.to` as the program `/bin/NAME`, linking it with:
   - `libc`, `libtobjc` and, if it imports modules of them, `libkit` and `libtisa`;
   - the program module: the selectors that no library defines, and the extensions of the program and of the libraries.
4. It leaves out the program's methods that no selector reaches ([ADR-0040](../docs/adr/0040-sections-collection-and-method-pruning.md)). `tobjc` reports, for each module, the selectors named outside its methods (`Output::mentions`) and those each method names (`Output::method_mentions`). `tobjc::named_selectors` follows them from what the program, the modules it imports and `libtobjc` name. `tos` compiles the program again with `tobjc::compile_keeping`, which puts only the methods of those selectors in the tables. The bodies of the others are still written and checked. Nothing refers to them, so the linker's collection drops them.

The demos are [`os/user/bin/zoo.to`](../os/user/bin/zoo.to) and [`os/user/bin/shapes.to`](../os/user/bin/shapes.to), which imports [`os/user/lib/to/Shapes.to`](../os/user/lib/to/Shapes.to). The utilities of `/bin`, which milestone M6 moved to TObjC, such as [`os/user/bin/wc.to`](../os/user/bin/wc.to), import the system layer, [`os/user/lib/to/System.to`](../os/user/lib/to/System.to) ([ADR-0036](../docs/adr/0036-tobjc-system-layer.md)).

## The runtime

A message is a call of `to_msgSend`, cast to the type of the method:

```c
((long (*)(id, SEL))to_msgSend)(dog, TO_sel_legs);
```

1. `to_msgSend` returns 0 at once if the receiver is `nil`.
2. Otherwise it searches the cache of the receiver's class and jumps to the implementation, which receives the caller's arguments, stack arguments included ([ADR-0053](../docs/adr/0053-faster-tobjc-runtime.md)).
3. If the cache does not have the selector, it saves the argument registers and calls `to_lookup`, which searches the class's methods and its superclasses', and adds what it finds to the cache.
4. A selector that no class implements ends the program with `abort`, after a message on standard error.

Selectors are unique strings. Every module refers to them as `TO_sel_…` symbols, and one generated module, the **program module**, defines each one once ([ADR-0031](../docs/adr/0031-tobjc-runtime-abi.md#selectors)).

**The C points back to the module.** Each statement of the C begins with a `#line` that gives its line in the `.to` file. An error that only `tricc` finds is then reported at that line, and the report shows the line of TObjC. The column is the C one, so no `^` is drawn. The errors of `tobjc` itself show the line with a `^` under the column.

## Tests

[`tests/lower.rs`](tests/lower.rs) compiles modules and checks:

- what the C holds;
- that `tricc` accepts it;
- the errors the compiler reports.

[`os/tests/objc.rs`](../os/tests/objc.rs) boots Triune OS with C programs that use the runtime, written by hand in the form the compiler emits. The programs are in [`os/tests/objc/`](../os/tests/objc/), and the cases they cover are:

- messages to `nil`;
- inheritance, `super` and class methods;
- 64-bit results and stack arguments through the trampoline;
- `respondsTo:` and `description`;
- reference counts and `dealloc`, and caches that grow ([`counts.to`](../os/tests/objc/counts.to));
- closures ([`closures.to`](../os/tests/objc/closures.to));
- `defer`, and errors thrown, propagated and caught ([`errors.to`](../os/tests/objc/errors.to), in TObjC);
- immortal literals;
- the abort on an unknown selector.
