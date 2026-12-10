# ADR-0034: Count TObjC references in the compiler, with owned results and no autorelease pools

- **Status:** Accepted
- **Date:** 2026-12-10
- **Affects:** `tobjc/` (compiler, runtime, language definition), `os/user/bin/*.to`, [ADR-0030](0030-triune-objective-c.md)'s phase F4

## Context

Phase F4 of M5 ([ADR-0030](0030-triune-objective-c.md#scope-of-the-first-version)) is automatic reference counting (ARC): the compiler inserts `to_retain` and `to_release`, and programs stop writing them. ADR-0030 lists for F4 "inserted retain and release, `autoreleasepool`, zeroing `weak`, `unowned`". It does not say who owns a value that a method returns, and that choice decides everything else.

Objective-C's ARC follows Cocoa's naming conventions. Methods of the `alloc`, `new`, `copy` and `init` families return an owned object (+1). Other methods return an object the caller does not own (+0). That object is kept alive by an *autorelease pool* until the pool ends. This needs a pool stack in the runtime, `autorelease` in every getter that returns a fresh object, and rules that depend on method names.

Swift took the other road: every function returns its result owned (+1), and the caller releases it when done. No pool is needed.

Triune OS processes have one thread and no run loop that would empty a pool. TObjC is also read by students, who should be able to predict each retain and release from the source.

[ADR-0033](0033-tobjc-userland.md) makes ARC a prerequisite of writing the userland in TObjC.

## Decision

### Ownership

Every value of an object type is either **owned** (+1: the holder must release it once) or **borrowed** (+0: someone else keeps it alive).

| Value | Ownership |
|-------|-----------|
| Result of a message, or of a TObjC function that returns an object | owned |
| `C(args)` | owned |
| A read of a `weak` reference | owned |
| A variable, a parameter, an instance variable, `self` | borrowed |
| A string literal, a class, `nil` | borrowed |
| Result of the `init` family: `super.init(…)`, `[x initWith…]` | borrowed: an `init` returns the `self` it received, which `C(args)` already owns |

There are **no autorelease pools**. `autoreleasepool` moves out of F4 to *Later*. This changes the scope of ADR-0030's phase F4, whose decision otherwise stands.

### Rules the compiler applies

- **Storing** a value into a strong variable, property or instance variable: an owned value is stored as it is; a borrowed one is retained first. The old value is released after the new one is stored. The runtime's `to_store(id *slot, id owned)` does this.
- **Arguments and receivers** are borrowed. An owned value used as an argument or a receiver goes into a temporary, released at the end of the statement.
- **A discarded result**, as in `f();`, is released when `f` returns an owned object.
- **`return e`:** an owned value leaves as it is; a borrowed one is retained first. Synthesized getters return `to_retain(ivar)`.
- **Strong locals** are released at the end of their scope, in reverse order. They are also released by `return`, `break` and `continue`, up to the scope those leave.
- **`guard let x = e`:** `x` is a strong local.
- **`??` and `?:`:** owned operands go into temporaries, and the result is borrowed. Temporaries start as 0, and `to_clear` releases and zeroes, so a branch that was not taken is harmless.
- **`dealloc`:** after the user's body, the compiler releases the class's own strong instance variables, with `to_clear(&ivar)`, and then sends `[super dealloc]`. A class with object instance variables and no `dealloc` gets a synthesized one.

### What a `.to` file may no longer write

| Construct | Why |
|-----------|-----|
| Sending `retain`, `release`, `autorelease` or `dealloc` | the compiler counts |
| Sending `alloc` explicitly | `C(args)` allocates and initializes in one owned value |
| `goto` in a function with strong locals | the compiler could not know which locals to release |
| Assigning to a parameter of an object type | parameters are borrowed, and an assignment would need to own the new value |
| Declaring an object variable directly in the body of a `switch` | a `case` could jump past its initialization, and leaving would release garbage |

Hand-written C, such as the tests of `os/tests/objc/`, keeps counting by hand.

### Weak and unowned references

- `weak` and `unowned` modify properties, fields and locals.
- **`weak` requires an optional type, `T?`.** A `weak` reference becomes `nil` when its object is freed.
  - The runtime keeps a side table, 61 lists hashed by an object's address, of the addresses of the `weak` references to it.
  - `to_weak_store(id *slot, id obj)` registers or moves an address.
  - `to_weak_load(id *slot)` returns the object retained (+1), or `nil`.
  - When `to_release` takes a count from 1 to 0, it zeroes the object's `weak` references **before** sending `dealloc`.
  - A `weak` local is unregistered at the end of its scope; a `weak` instance variable, in the synthesized part of `dealloc`.
- **`unowned` accepts `T`.** It is not counted, and a read is borrowed. If the object is freed first, the reference dangles: the language definition says so, and the compiler does not check it.

### Runtime additions

| Function | Does |
|----------|------|
| `to_store(id *slot, id owned)` | stores `owned` into `*slot` and releases the old value |
| `to_clear(id *slot)` | releases `*slot` and sets it to 0 |
| `to_weak_store`, `to_weak_load` | as above |
| `to_live_objects()` | returns the number of objects allocated and not yet freed, so tests and demos can check for leaks |

[ADR-0031](0031-tobjc-runtime-abi.md#reference-counts) lists them.

### Phases

F4 is built in two steps, each in its own commit:

| Step | Content |
|------|---------|
| F4a | strong references: the rules above, `to_store`, `to_clear`, `to_live_objects`; the demos drop their `retain` and `release` |
| F4b | `weak` and `unowned`, with the side table; a demo with a cycle between a parent and its children, broken by `weak` |

## Alternatives considered

### Objective-C's conventions, with autorelease pools

Ownership would follow method names, and getters would return autoreleased objects. This was not chosen:

- The runtime would need a pool stack, and every program an outer pool.
- A loop that creates objects would need its own pool, or memory would grow until the pool ends.
- A reader would have to know the naming families to tell whether a call returns +0 or +1.

Swift's rule is one sentence: results are owned, and the compiler releases them.

### Results returned borrowed, with no pools

A method could not return an object it has just created: nothing would keep it alive between the return and the caller's retain. This rules out every factory and `description`.

### Garbage collection

A tracing collector would need to know the roots on the stack and in registers, which `tricc` does not describe. It would also move TObjC away from Objective-C, which this language follows.

## Consequences

- A reader can predict every retain and release: every object result is released once by its caller, unless it is stored.
- The runtime stays small: no pools, and one side table that only `weak` uses.
- The generated C gains temporaries, which the operator comma releases inside conditions. A message chain such as `a.name().length()` releases its intermediate result at the end of the statement.
- Objects live until the end of the statement or scope that holds them. The output of `zoo` changes order, and its boot test changes with it.
- `goto` and assigning to parameters are lost in functions that hold objects. Neither is used by the demos or needed by the planned utilities.
- Code that relies on autorelease, ported from Objective-C, must be rewritten to return owned values.
- `unowned` can dangle. It is offered for references that are known to outlive the holder, and should be rare.
