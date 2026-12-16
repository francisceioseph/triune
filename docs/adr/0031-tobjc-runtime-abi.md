# ADR-0031: Lay out TObjC objects and classes as C structures, and send messages through trampolines in TAS

- **Status:** Accepted; its lookup functions, the scalar fields of its structures and the meaning of `refcount` are superseded by [ADR-0053](0053-faster-tobjc-runtime.md)
- **Date:** 2026-12-09
- **Affects:** `tobjc/runtime/`, the C that `tobjc` emits, `tos`

## Context

[ADR-0030](0030-triune-objective-c.md) adds Triune Objective-C (TObjC), compiled to Tri-C. A program's modules are compiled one at a time, then linked with `libtobjc` into a Triune OS executable. The compiler and the runtime must agree on:

- how an object and a class are laid out;
- what a selector is, and how two modules come to name the same one;
- how a message is sent, to `nil` included, and how `super` is reached;
- what the generated C symbols are called.

The constraints come from what exists:

- Tri-C has no unions, no designated initializers and no compound literals ([tricc/README.md](../../tricc/README.md)). Its static initializers may hold addresses and pointer casts.
- A pointer is a word in a register and 8 octets in memory ([spec §11.2](../../spec/11-c-abi.md#112-pointers)).
- Arguments travel in `a0`–`a5`, then on the stack ([spec §11.5](../../spec/11-c-abi.md#115-calling-a-function)).
- `tld` neither runs constructors nor merges equal strings.

## Decision

### Types

```c
typedef struct TOObject *id;
typedef struct TOClass *Class;
typedef const char *SEL;
typedef void (*IMP)(void);
```

### Objects

Every object begins with this header:

```c
struct TOObject {
    struct TOClass *isa;     /* the object's class */
    __tword refcount;        /* > 0 alive, −1 immortal */
};
```

- `isa` is at offset 0 and `refcount` at offset 9, the first multiple of 3 after the pointer's 8 octets.
- The structure is aligned to 24 ([spec §11.3](../../spec/11-c-abi.md#113-structures-and-unions)) and its size is 24.
- An instance begins with the header. Each class's own instance variables follow, the root's first, each class's in a structure of its own at an offset that the runtime sets ([ADR-0032](0032-tobjc-modules-and-types.md#1-interfaces)). A pointer to an instance is a pointer to each of its ancestors.
- `refcount` −1 marks an object that is never freed: classes and string literals.

### Classes

```c
struct TOMethod {
    SEL sel;
    IMP imp;
};

struct TOClass {
    struct TOClass *isa;              /* the metaclass */
    __tword refcount;                 /* −1 */
    struct TOClass *superclass;       /* 0 for a root class */
    const char *name;
    long instance_size;               /* trytes; 0 until the runtime lays the class out */
    long method_count;
    const struct TOMethod *methods;
    struct TOExtension *extensions;   /* 0; filled by the runtime */
    struct TOCacheEntry *cache;       /* 0; allocated by the runtime */
    long cache_size;                  /* 0 */
    long ivar_base;                   /* 0; where its own instance variables start */
    long ivar_size;                   /* the size of its own instance variables */
};
```

- The compiler gives `ivar_size`, the size of `struct <M>_<C>_ivars`, and leaves `instance_size` 0. The runtime lays the class out before its first instance ([ADR-0032](0032-tobjc-modules-and-types.md#1-interfaces)).
- A class written by hand gives its `instance_size`. It is then laid out already: the Foundation's classes do this.

- A class is an object: its first two members are an object's header.
- The compiler emits each class and its **metaclass** as static, positional initializers, complete at link time.
- A metaclass holds the class methods:
  - Its `isa` is the root class's metaclass.
  - Its `superclass` is the superclass's metaclass. For the root class's metaclass, it is the root class, as in Objective-C, so that classes answer the root's instance methods.

### Selectors

- A selector is the address of a NUL-terminated string holding its name, for example `resizeWithWidth:height:animated:`.
- A module refers to selector `s` as `extern const char TO_sel_<s>[]`, where `<s>` is the name with every `:` replaced by `_`.
- The driver generates one more module, the **program module**, which defines each selector the program's modules use, once. So two selectors are equal when their addresses are, and the runtime compares addresses only.
- Two different names that mangle alike, such as `a_:` and `a:_`, are an error that the driver reports.

### Sending a message

`to_msgSend` and `to_msgSendSuper` are written in TAS, because C cannot pass on a variable argument list:

```c
id to_msgSend(id receiver, SEL sel, ...);
id to_msgSendSuper(struct TOSuper *super, SEL sel, ...);

struct TOSuper {
    id receiver;
    Class cls;      /* where the lookup starts */
};
```

**`to_msgSend`:**

1. If `a0` is 0, it returns with `a0` = `a1` = 0, so a message to `nil` gives 0, `nil` or `false`, including as a 64-bit value.
2. Otherwise it stores `a0`–`a5` and `ra` in a frame of 24 trytes and calls `IMP to_lookup(id receiver, SEL sel)`.
3. It reloads the registers, frees the frame and jumps to the implementation with `JALR r0`.
4. The implementation finds `sp`, `ra` and its arguments, stack arguments included, as the caller left them, and returns straight to the caller.

**`to_msgSendSuper`** does the same with `IMP to_lookup_super(struct TOSuper *super, SEL sel)`, then puts `super->receiver` in `a0` before the jump. The generated C fills a local `struct TOSuper` with `to_super(&s, receiver, cls)`, which returns `&s`, so that the send stays one expression.

**An implementation** is a C function whose first two parameters are the receiver and the selector:

```c
long TO_imp_Zoo_Dog_legs(struct Zoo_Dog *self, SEL _cmd);
```

**The generated C** sends a message by casting `to_msgSend` to the implementation's type:

```c
((long (*)(id, SEL))to_msgSend)((id)dog, TO_sel_legs);
```

Structures are never passed or returned by value in a message. A structure returned through hidden memory would take `a0`, which the nil test reads.

### Lookup

`to_lookup` finds the implementation for the receiver's class:

1. **The class's cache.** It is an open-addressing table of `{ SEL, IMP }` keyed by the selector's address. `malloc` allocates it on the first miss, and it doubles when half full.
2. **On a miss, the class's methods.** The extensions come first, so an extension replaces a method. The class's own table follows, then the superclass, up to the root.
3. **On the first miss in the program,** before any search, the runtime attaches the extensions listed by the program module's `TO_extensions` (a table ended by 0; empty until extensions exist).
4. **If no class has the selector,** the runtime writes `<class> does not respond to <selector>` to standard error and calls `abort`.

### Reference counts

- `to_retain` adds 1 to `refcount` and `to_release` subtracts 1. Both ignore −1 and `nil`.
- When `to_release` takes the count from 1 to 0, it sends `dealloc`. The root class's `dealloc` calls `to_free`, which calls `free`.
- For ARC ([ADR-0034](0034-tobjc-arc.md)), `to_store(id *slot, id owned)` puts `owned` into `*slot`, releases the old value and returns `owned`; `to_clear(id *slot)` releases `*slot` and sets it to `nil`.
- `to_weak_store(id *slot, id obj)` makes `*slot` a weak reference to `obj` and returns `obj`. A side table, 61 lists hashed by the object's address, records the address of each weak reference to an object that can be freed. `to_weak_load(id *slot)` returns `*slot` retained. When `to_release` takes a count to 0, it sets the object's weak references to `nil` and removes them from the table, before it sends `dealloc`.
- `to_array_literal(long n, ...)` and `to_dictionary_literal(long n, ...)` create a `TOArray` of the `n` objects that follow, or a `TODictionary` of the `n` pairs of key and value that follow, by sending `alloc`, `init`, `add:` and `set:forKey:` ([ADR-0035](0035-tobjc-ternary-control-and-foundation.md#3-literals)). The result is owned.
- `to_live_objects()` returns the number of objects `to_alloc` made that `to_free` has not freed; tests and demos check it for leaks.
- A Triune OS process has one thread, so plain loads and stores are enough ([ADR-0030](0030-triune-objective-c.md#reference-counts)).

### Allocation

- `to_alloc(Class cls)` first lays out `cls` and its superclasses if they are not: `ivar_base` is the superclass's `instance_size` rounded up to 24, and `instance_size` is `ivar_base + ivar_size`.
- It takes `cls->instance_size` trytes from `malloc`, which aligns them to 24, and fills them with 0.
- It sets `isa` to `cls` and `refcount` to 1.
- `to_created(id obj, Class cls)` returns `obj`, or, if it is `nil`, writes `cannot create a <class>: out of memory` to standard error and calls `abort`. The compiler wraps `C(args)` in it, since that expression is never `nil` ([ADR-0032](0032-tobjc-modules-and-types.md#5-non-null-types)).

### Names of generated symbols

| Symbol | Meaning |
|--------|---------|
| `TO_cls_<M>_<C>`, `TO_meta_<M>_<C>` | class `C` of module `M` and its metaclass |
| `struct <M>_<C>_ivars` | the class's own instance variables |
| `TO_imp_<M>_<C>_<s>`, `TO_cimp_<M>_<C>_<s>` | instance and class method for selector `s` |
| `TO_methods_<M>_<C>`, `TO_cmethods_<M>_<C>` | their tables |
| `TO_str_<M>_<n>` | string literal *n* of module `M` |
| `TO_sel_<s>` | selector `s`, in the program module |

The module name prefix keeps the names of two modules apart. A clash that remains is reported: `tld` reports a symbol defined twice, and the driver reports two selectors that mangle alike.

### String literals

A string literal is an immortal instance of `TOString`, emitted by the compiler as a static structure:

```c
struct TOString {
    struct TOObject base;
    long length;            /* octets, without the NUL */
    const char *chars;
};
```

## Alternatives considered

### Write `to_msgSend` in C, one function per signature

The compiler would emit one lookup call and one call through a function pointer at each send. That needs no assembly, but:

- it doubles the code at every send;
- it gives up the single entry point that the cache and later optimizations can use.

### Selectors as small integers

Interning names into numbers at startup needs a constructor or a global numbering at link time. Unique strings give the same comparison cost through the program module, and a selector stays readable in a debugger.

### Register classes at startup

All classes are known when the program is linked, so their tables can be complete. Registration is then only needed for extensions, and doing it lazily needs no change to `crt0.s`.

### A reference count in octets (`long`)

`__tword` arithmetic is a single `ADDI`, and the count fits in the object header's padding before offset 24 either way.

## Consequences

- The C that `tobjc` emits is ordinary Tri-C: structures, functions and positional tables, which a reader can follow.
- Each send costs a call into `to_msgSend`. On a cache hit that is a short C lookup, about a few dozen instructions. A lookup in assembly can come later without changing the ABI.
- Messages cannot pass structures by value. Programs pass pointers instead.
- Equal selectors are one address only in a program linked by the `tobjc` driver. Modules linked another way must be given a program module.
