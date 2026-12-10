# ADR-0035: Add ternary control flow to TObjC, write its Foundation in TObjC, and make only the collections generic

- **Status:** Accepted
- **Date:** 2026-12-10
- **Affects:** `tobjc/` (compiler, runtime, language definition), `tos`, `os/user/bin/*.to`

## Context

Phase F5 of M5 ([ADR-0030](0030-triune-objective-c.md#scope-of-the-first-version)) brings `branch`, `<=>`, `tribool` and its operators; boxed and collection literals; `TONumber`, `TOArray` and `TODictionary`; and erased generics. ADR-0030 settles the values of `bool` and `tribool`, but not:

- what C each ternary construct becomes;
- in which language the new Foundation classes are written;
- how a program reaches them without importing them;
- how literals create objects, given that Tri-C has no compound literals or designated initializers;
- how far generics go.

[ADR-0033](0033-tobjc-userland.md) needs collections and strings that split and join for the utilities of M6. [ADR-0034](0034-tobjc-arc.md) gives F5 owned results and ARC to build on.

`tricc` already has what the lowering needs: the comma operator, `switch` lowered to a ternary search with `B3`, and `__builtin_tmin` and `__builtin_tmax` ([ADR-0019](0019-tri-c-ternary-operators.md), [ADR-0022](0022-tricc-design.md)). It does not change.

## Decision

### 1. Ternary control flow

**Types.**

- `tribool` is its own type, `__trit` in C, apart from `trit`.
- A `bool` becomes a `tribool` where a value is stored and where `true` or `false` is written in a `tribool` context: `true` gives 1, `false` gives −1, as `(b ? 1 : -1)`.
- `unknown` is a keyword, and a `tribool` only.

**Operators.**

| Expression | Operands | Result | C |
|------------|----------|--------|---|
| `a <=> b` | integers | `trit` | `(TO_a = a, TO_b = b, (TO_a > TO_b) - (TO_a < TO_b))`, with `long` temporaries of the function |
| `a &&& b` | `tribool` | `tribool` | `__builtin_tmin(a, b)` |
| <code>a &#124;&#124;&#124; b</code> | `tribool` | `tribool` | `__builtin_tmax(a, b)` |
| `~~~a` | `tribool` | `tribool` | `-(a)` |

A `bool` operand of `&&&`, `|||` or `~~~` is converted first. The lexer takes the longest of `<=>`, `&&&`, `|||` and `~~~` before shorter tokens.

**`branch`.**

```
branch (e) {
case -1: …
case 0: …
case 1: …
}
```

- `e` is a `trit` or a `tribool`.
- There are exactly three cases, none repeated: −1, 0 and 1, or `false`, `unknown` and `true`, in any order.
- It becomes `switch ((long)(e)) { case -1: { … } break; … }`, which `tricc` lowers with `B3`.
- Each case ends by itself. A `break` that would leave a case directly, outside a nested loop or `switch`, is an error.

### 2. The Foundation, written in TObjC

- `TOObject` and `TOString`'s basic methods stay in C, in `foundation.c`: the runtime needs them.
- The new classes are a module, `tobjc/runtime/Foundation.to`, `module Foundation;`, compiled by `tobjc` with ARC:

| Class | Methods |
|-------|---------|
| `TONumber` | `init(long:)`, `longValue`, `compare(_:) -> trit`, `isEqual(_:)`, `hash`, `description` |
| `TOArray` | `count`, `at(_:)`, `add(_:)`, `removeLast`, `contains(_:)`, `joined(separator:)`, `description` |
| `TODictionary` | `set(_:forKey:)`, `object(forKey:) -> id?`, `count`, `keys` |

- `TOArray` is mutable. It retains its elements and releases them in `dealloc`. Its storage is a C array, through `malloc` and `realloc` reached with `cimport`.
- `TODictionary` is an open hash table that uses `hash` and `isEqual:`.
- Extensions in the same module:
  - of `TOObject`: `isEqual:` by identity, `hash` by address;
  - of `TOString`: `isEqual:`, `hash`, `description` (the string itself), `appending(_:)`, `components(separatedBy:)`.
- The collections keep their elements in `id *`, a C array that ARC does not count. `id *` is allowed as a type for this, and only `id` takes `*`: a class name with `*` stays an error. Code that uses `id *` retains and releases what it stores, with the runtime's `to_retain` and `to_release`.
- Selectors follow the rule of [ADR-0030](0030-triune-objective-c.md#selectors): `object(forKey:)` is `objectWithForKey:`, `joined(separator:)` is `joinedWithSeparator:`, and `components(separatedBy:)` is `componentsWithSeparatedBy:`.

**Implicit import.**

- Every module except `Foundation` itself sees `Foundation`'s interface without writing `import`.
- `tobjc` compiles that interface once per process and keeps it. A program's own `Loader` still finds every other module.
- `tos` compiles `Foundation.to` with the runtime into `libtobjc`, and merges its selectors and extensions into each program module.
- The interface's `cimport` lines, `stdio.h`, `stdlib.h` and `string.h`, reach every module's C, as any imported interface's do.
- An interface is read with all its classes first, then their methods, so an extension may name a class declared after it.

### 3. Literals

| Literal | Becomes | Ownership |
|---------|---------|-----------|
| `#42`, `#(e)` | `TONumber(long: e)` | owned |
| `[a, b]` | `to_array_literal(2, a, b)` | owned |
| `["k": v]` | `to_dictionary_literal(1, "k", v)` | owned |
| `[]`, `[:]` | an empty array, an empty dictionary | owned |

- `to_array_literal` and `to_dictionary_literal` are variadic functions of `runtime.c`. They send `alloc`, `init`, `add:` and `set:forKey:`.
- After `[`, the parser reads an expression and looks at the next token: `,` or `]` makes an array, `:` a dictionary, and a name a message.

### 4. Generics, for the collections only

- Type parameters are declared only in the `Foundation` module: `class TOArray<Element>`, `class TODictionary<Key, Value>`. In any other module, a type parameter is an error that names it *Later*.
- Type arguments, as in `TOArray<TOString>`, may be written in any type.
- Inside the class, a parameter is erased to `id` in the generated C.
- In a message, the method's signature takes the receiver's type arguments. Without arguments, a parameter is `id`.
- Assignment is invariant in the arguments, and `id` matches any of them.
- `[a, b]` is `TOArray<C>` when every element is of class `C`, and `TOArray<id>` otherwise. Dictionary literals follow the same rule for keys and values.
- Interfaces (`.toi`) print and read type arguments.
- A type argument is an object type without `?`, and a class gets as many as it has parameters, or none.
- Inside the class, a parameter receives messages as an `id` does.
- A subclass of a collection has no parameters: the methods it inherits take and give `id`.
- `>>` closes two lists of arguments, as in `TOArray<TOArray<TOString>>`.

### Phases

| Step | Content |
|------|---------|
| F5a | ternary control flow (section 1) |
| F5b | the Foundation in TObjC and the literals (sections 2 and 3) |
| F5c | generics of the collections (section 4) |

Each step is its own commit.

## Alternatives considered

### The new classes in C, like `TOObject`

They would be written as the hand-written tests of `os/tests/objc/` are: tables, `to_msgSend` casts, manual counts. They would not use ARC, and would not show the language working on real data structures. Writing them in TObjC also tests ARC and generics on code that every program links.

### Generic classes for every module

User-defined generic classes need rules for constraints, variance and interfaces that the collections do not. They are left for *Later*, when a program needs one.

### `branch` lowered to `if`/`else`

Two comparisons per `branch` would hide the point of the construct. `switch` lets `tricc` emit one `CMP` and one `B3`.

### Literals as C compound literals

Tri-C has neither compound literals nor designated initializers ([ADR-0030](0030-triune-objective-c.md#context)). A variadic runtime function needs neither.

## Consequences

- Every TObjC program links the Foundation module, and grows. [ADR-0033](0033-tobjc-userland.md) measures the sizes in M6.
- The Foundation is compiled by the compiler it serves: a bug in ARC or generics shows in every program.
- `tos` must build the Foundation before any TObjC program, and the OS tests take longer.
- Generic code in user modules waits for a later ADR.
- `tribool` and `trit` are distinct types, so a `trit` from `<=>` cannot be used as a `tribool` without a cast.
