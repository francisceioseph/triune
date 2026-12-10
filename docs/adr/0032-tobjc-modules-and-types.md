# ADR-0032: Share TObjC modules through text interfaces, and add extensions, protocols and non-null types at compile time

- **Status:** Accepted
- **Date:** 2026-12-09
- **Affects:** `tobjc/`, [tobjc/language.md](../../tobjc/language.md), `tos`

## Context

Phase F3 of milestone M5 ([ADR-0030](0030-triune-objective-c.md#scope-of-the-first-version)) adds four things to Triune Objective-C:

- imports between modules;
- visibility;
- extensions and protocols;
- non-null types.

[tobjc/language.md](../../tobjc/language.md) says what each one means to a programmer. It leaves several questions open:

- what a module's interface holds, and who writes it;
- where the modules that programs share are kept;
- how a subclass in another module lays out its instance variables;
- how an extension reaches its class when it is in another module;
- whether protocols exist at run time;
- how far the compiler checks `nil`.

The constraints come from what exists:

- A module is one `.to` file, compiled alone to one C file ([ADR-0030](0030-triune-objective-c.md)).
- In F2, a subclass's instance structure embedded its superclass's ([ADR-0031](0031-tobjc-runtime-abi.md#objects)). Compiling a subclass therefore needed the superclass's full layout.
- The runtime already has `struct TOExtension` and attaches the extensions listed by the program module, lazily ([ADR-0031](0031-tobjc-runtime-abi.md#lookup)).
- `tos` rebuilds every program from its sources each time. Nothing is installed or versioned.

## Decision

### 1. Interfaces

**What `tobjc` writes.** When `tobjc` compiles module `M`, it also writes `M`'s **interface**, `M.toi`.

**Format.** The interface is TObjC text, which the same parser reads, in *interface mode*: methods and functions end with `;` in place of a body. It holds:

1. `module M;`.
2. `M`'s `cimport` and `import` lines, so that the types it names can be found.
3. The **public** declarations of `M`:
   - classes, with their public methods, written without bodies;
   - extensions;
   - functions;
   - variables, without their initializers;
   - the public properties of a public class, for their accessors.

An interface holds no instance variable that is not a public property, and no field. Where they are stored stays the module's own (§2).

**Importing.** `import M;` reads `M.toi`, then, the same way, every interface that `M.toi` imports.

- Only `M`'s own declarations become nameable in the importing module. The classes of the modules that `M` imports are known only for layout and types.
- `import M { A, B };` makes only `A` and `B` nameable. Naming anything else that `M` does not make public is an error.
- An interface that imports, directly or not, the module being compiled, or an interface it is reading, is an error: modules may not import each other.
- The extensions in `M.toi` always apply, whatever names the import lists.

**Names.** A class name is unique in a program: two modules that declare the same class name cannot be linked together, and the compiler reports it as soon as both are visible. The mangling of [ADR-0031](0031-tobjc-runtime-abi.md#names-of-generated-symbols) already holds the module's name; uniqueness keeps source names unambiguous. The Foundation's classes are always visible.

**Library modules.** Modules that programs share live in `os/user/lib/to/M.to`.

- `tos` compiles each library module after those it imports, and keeps their interfaces in memory.
- It links a program with the library modules it imports, directly or not.
- `tobjc`, the command, writes `M.toi` next to `M.c`, and looks for imported interfaces in the module's directory, then in each `-I` directory.

**Layout at run time.** A class's own instance variables form a structure of their own, `struct <M>_<C>_ivars`. The superclass's structure is not embedded. The runtime places that structure in an instance at an offset fixed at run time, as Objective-C 2 does with its "non-fragile" instance variables:

- The compiler sets the class's `ivar_size` to the structure's size, or 0 without instance variables, and leaves its `instance_size` at 0 ([ADR-0031](0031-tobjc-runtime-abi.md#classes)).
- Before the first instance, `to_alloc` lays the class out, its superclasses first. `ivar_base` is the superclass's `instance_size` rounded up to 24, the largest alignment ([spec §11.6](../../spec/11-c-abi.md#116-the-stack)). `instance_size` is `ivar_base + ivar_size`.
- A method reaches instance variable `x` of its class `C` as `((struct M_C_ivars *)((char *)self + TO_cls_M_C.ivar_base))->x`. `self` is an `id`.
- A class whose `instance_size` is not 0 is already laid out. This covers the Foundation's classes and classes written by hand in C, which embed their superclass's structure as before.

So a module's instance variables can change without recompiling the modules that subclass its classes.
### 2. Visibility

- `public` before a class, extension, function, variable, method, initializer or property puts it in the interface.
- Everything else is `internal`. A module is one file, so `internal` and file-private are the same thing.
- `private` keeps its meanings:
  - before a class member, a field without accessors;
  - at the top level, a C `static`.
- A property that is not public is not in the interface, and neither are fields. A method that is not public is not in the interface. Another module cannot send either one: the compiler reports that the class does not respond. At run time the method is still in the class's table, because messages are dynamic.
- Methods of another module cannot name its instance variables, even inherited ones. They use the accessors.

### 3. Extensions

`extension C { … }` adds methods and class methods to class `C`. It cannot add properties or fields, which would change `C`'s layout. It cannot declare `dealloc`, which the compiler chains through the class's own.

**Replacing a method.** An extension method whose selector is already a method of `C`, or of a superclass, replaces it for `C` and its subclasses that do not override it ([ADR-0031](0031-tobjc-runtime-abi.md#lookup)). Its parameter and result types MUST be the same.

**Lowering.**

- **Of a class of the same module.** The methods are merged into the class's own tables. It costs nothing at run time.
- **Of a class of another module, the Foundation's included.** All the module's extensions of `C` become one table:
  - The methods are named `TO_imp_<M>_<C>_<sel>` and `TO_cimp_<M>_<C>_<sel>`, where `M` is the module that extends.
  - The tables are `TO_xmethods_<M>_<C>` and `TO_cxmethods_<M>_<C>`.
  - The extensions are `struct TOExtension TO_ext_<M>_<C>` and `TO_cext_<M>_<C>`. They point at the class and at its metaclass respectively.

**Linking.** The compiler reports each extension, with its class and selectors, to the driver. The program module lists them in `TO_extensions[]`, and the runtime attaches them on its first miss, as before.

**Conflicts.** Two extensions that give one class the same selector make the program an error when the program module is generated.

### 4. Protocols

**Protocols exist only at compile time.** The runtime ABI does not change, and there is no `conformsTo:` (*Later*).

**Declaring one.** `protocol P : Q, R { … }` declares instance methods, without bodies. Some may be marked `optional`. P inherits the methods of Q and R. Class methods and initializers are not allowed in a protocol.

**Adopting one.** `class C : S, P, Q` and `extension C : P` adopt protocols.

- The first name after the colon is the superclass unless it names a protocol. In that case all the names are protocols, and the superclass is `TOObject`.
- For every method of P and of the protocols it inherits, C, a superclass of C or an extension MUST have a method of the same selector and the same types, unless the method is `optional`.

**Default methods.**

- `extension P { … }` gives P's methods default implementations, and MAY add other methods. It MUST be in P's module.
- A class or extension that adopts P without one of those methods gets a copy, compiled again for each adopter, with `self` typed as the adopter.
  - The copy of a class's default goes into the class's table: `TO_imp_<M>_<C>_<sel>`.
  - The copy of an extension's default goes into the extension's table.
- So that other modules can adopt P, the interface repeats the default methods *with their bodies*: their source, written back from their tokens. The interface parser accepts bodies wherever a method may have one.

**Protocol types.** P, as a type, is an object of a class that adopts P. In the C it is an `id`. §5 checks what is stored in one.

- A message to it MUST be one of P's methods, of the protocols P inherits, or of `TOObject`. Its type comes from there.
- An `optional` method MUST be sent in brackets, `[x m]`, or with `?.`. The dot spelling `x.m()` is rejected. If the receiver does not implement the method, the program aborts, as for any message that is not understood. A program checks first with `x.respondsTo(#selector(m))`.

**Selectors as values.** `#selector(m)`, `#selector(m(a:b:))` and `#selector(m(_:))` are expressions of type `SEL`. They name the selector of a method declared with those labels, by the rule of [ADR-0030](0030-triune-objective-c.md#selectors): `#selector(resize(width:height:))` is `resizeWithWidth:height:`. Each lowers to the selector's symbol, `TO_sel_…`, which the program module defines.

### 5. Non-null types

**Which types may be `nil`.** An object type is non-null unless it is written with `?`: `T?`, `id?`, `Class?`, `P?`. In the C, both are `id` or `Class`.

| Expression | Type |
|------------|------|
| `nil` | `id?` |
| a string literal, `self`, a class name, `C(args)` | non-null |
| `e?.m()`, `e?.p` | the method's result: `R?` for an object type `R`, the scalar itself otherwise (0 when `e` is `nil`) |
| `a ?? b` | `b`'s type |
| `(T)e` | `T`, unchecked |

**Storing a value.** Storing means an initializer, an assignment with `=`, an argument of a message or of a function, or a `return`. Storing a `T?` or `nil` into a non-null `T` is an error. The compiler also checks the class:

- A `D` can be stored in a `C` if `D` is `C` or a subclass.
- A `D` can be stored in a protocol type `P` if `D` or a superclass adopts `P`, or a protocol that inherits it.
- A `Q` can be stored in a `P` if `Q` inherits `P`.
- `id` is stored, and receives, anything.

C values are not checked.

**Sending to a value that may be `nil`.**

- Every spelling that does not say `?` is an error: `e.m()`, `e.p` and `[e m]`. The program uses `e?.m()`, or binds `e` with `guard let`. As in Swift, sending to a value that may be `nil` is always written as such.
- `?.` sends the same message, since `to_msgSend` already answers `nil` with 0.

**`a ?? b`.** `a` MUST be an object. The compiler gives each `??` a temporary, `id TO_tmp_<n>`, declared at the start of the function, and writes `((TO_tmp_<n> = a) ? TO_tmp_<n> : (id)(b))`. So `b` is evaluated only when `a` is `nil`. `??` is used inside functions and methods only.

**`guard let x = e else { … }`.**

- `e` MUST be an object.
- The `else` block MUST end with `return`, `break`, `continue`, `goto` or a call of `abort` or `exit`. The check reads the last statement only.
- `x` has `e`'s type without `?` in the rest of the enclosing block.
- It lowers to `id x = e; if (!x) { … }`.

**Variables.**

- A non-null object variable, local or global, needs an initializer.
- A non-null instance variable is not checked: it holds `nil` until an initializer sets it, as in Objective-C with `nonnull`.
- There is no flow analysis beyond `guard let`.

**Creating an object.** `C(args)` is non-null. `to_alloc` may return `nil` when memory runs out, so the compiler wraps the creation in `to_created`, which aborts in that case ([ADR-0031](0031-tobjc-runtime-abi.md#allocation)). Foundation's `alloc` is declared `id?`.

**Migration.** F2 code that stores `nil` in an object variable declares it `T?`.

## Alternatives considered

### A binary or JSON interface

An interface in its own format needs its own reader and writer, and nobody can read it. A text interface in the language is read by the existing parser, shows a module's public face at a glance, and is a useful document by itself.

### Interfaces with every instance variable

The interface could list a public class's instance variables, and a subclass in another module could embed the superclass's structure, as in Objective-C 1. That needs no runtime step, and `tos` always rebuilds everything. But it makes a module's private storage part of its interface, and a change to it breaks every module that subclasses it ("fragile" instance variables). The offset costs one load and one addition per access.

### Brackets as the way to send to `nil`

`[e m]` could stay allowed on a `T?`, as Objective-C's way of messaging `nil`, with an `R?` result. The checks would then have a hole that needs no `?`, and the two spellings would mean different things.

### One directory per program

Each program could keep its modules in `os/user/bin/NAME/`. Then nothing would be shared between programs, and library modules would have to be copied.

### Extensions merged at link time

The driver could merge every extension into its class's table and need no runtime attachment. That needs the driver to rewrite C or objects, while the runtime already attaches extensions in a few lines.

## Consequences

- Programs can be split into modules, and modules shared through `os/user/lib/to/`.
- A class's instance variables can change without recompiling the modules that import or subclass it. Every access to an instance variable reads the class's `ivar_base`.
- ADR-0031's class structure gains `ivar_base` and `ivar_size`.
- An extension in another module costs one attachment at the first miss, and one more search per extension at each cache miss.
- Visibility is enforced by the compiler only. A message built at run time can still reach an internal method.
- Class names are global to a program.
