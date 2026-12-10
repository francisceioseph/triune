# ADR-0032: Share TObjC modules through text interfaces, and add extensions, protocols and non-null types at compile time

- **Status:** Proposed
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
- how an extension reaches its class when it is in another module;
- whether protocols exist at run time;
- how far the compiler checks `nil`.

The constraints come from what exists:

- A module is one `.to` file, compiled alone to one C file ([ADR-0030](0030-triune-objective-c.md)).
- A subclass's instance structure embeds its superclass's ([ADR-0031](0031-tobjc-runtime-abi.md#objects)). Compiling a subclass therefore needs the superclass's full layout.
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
   - variables, without their initializers.
4. **All** the instance variables of a public class, public or not, in order, each marked `public`, `internal` or `private`. A subclass in another module lays its own instance variables out after them.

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

### 2. Visibility

- `public` before a class, extension, function, variable, method, initializer or property puts it in the interface.
- Everything else is `internal`. A module is one file, so `internal` and file-private are the same thing.
- `private` keeps its meanings:
  - before a class member, a field without accessors;
  - at the top level, a C `static`.
- A property that is not public is laid out in the interface but has no accessors there. A method that is not public is not in the interface. Another module cannot send either one: the compiler reports that the class does not respond. At run time the method is still in the class's table, because messages are dynamic.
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

**Protocol types.** P, as a type, is an object of a class that adopts P. In the C it is an `id`.

- A message to it MUST be one of P's methods, of the protocols P inherits, or of `TOObject`. Its type comes from there.
- An `optional` method MUST be sent in brackets, `[x m]`. The receiver may not implement it, and then the program aborts, as for any message that is not understood. The dot spelling `x.m()` is rejected.
- Assigning an object whose class does not adopt P to a P is not checked yet; F3c checks types at assignment.

### 5. Non-null types

To be written in phase F3c, with these limits:

- A non-null local object variable needs an initializer.
- A non-null instance variable is not checked: it holds `nil` until an initializer sets it.
- There is no flow analysis beyond `guard let`.

## Alternatives considered

### A binary or JSON interface

An interface in its own format needs its own reader and writer, and nobody can read it. A text interface in the language is read by the existing parser, shows a module's public face at a glance, and is a useful document by itself.

### Interfaces without private instance variables

Objective-C 2 keeps instance variables out of headers and finds their offsets at run time ("non-fragile" instance variables). That needs offsets in variables and a runtime step at class loading, which ADR-0031 avoids. `tos` always rebuilds everything, so a fragile layout costs nothing here.

### One directory per program

Each program could keep its modules in `os/user/bin/NAME/`. Then nothing would be shared between programs, and library modules would have to be copied.

### Extensions merged at link time

The driver could merge every extension into its class's table and need no runtime attachment. That needs the driver to rewrite C or objects, while the runtime already attaches extensions in a few lines.

## Consequences

- Programs can be split into modules, and modules shared through `os/user/lib/to/`.
- Changing a public class's instance variables means recompiling the modules that import it. `tos` always does.
- An extension in another module costs one attachment at the first miss, and one more search per extension at each cache miss.
- Visibility is enforced by the compiler only. A message built at run time can still reach an internal method.
- Class names are global to a program.
