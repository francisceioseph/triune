# ADR-0094: Give Tri-C unions, bit-fields, designated initializers, compound literals and a checked const

- **Status:** Proposed
- **Date:** 2026-12-22
- **Affects:** [spec §11.3](../../spec/11-c-abi.md#113-structures-and-unions), [§11.5](../../spec/11-c-abi.md#115-calling-a-function), `tricc`

## Context

[ADR-0018](0018-tricc-compiler.md) and [ADR-0022](0022-tricc-design.md) began with a subset of C and left the rest for later. Programs written elsewhere use the rest: Lua, for one, keeps its values in unions. The spec lays out unions, but says nothing about bit-fields, whose layout C leaves to each platform.

The project owner delegated this phase and left this ADR *Proposed* for review.

## Decision

`tricc` accepts, as C11 has them:

- `union`, and anonymous structures and unions inside others;
- bit-fields of every binary integer type;
- initializers with designators, `.name` and `[index]`, in any order, and with inner braces left out;
- compound literals, `(T){ … }`;
- an array without a length as the last member of a structure.

**Layout of bit-fields.** That of the System V ABI for x86-64, as Linux uses it: a bit-field of type *T* and *w* bits takes the next *w* bits, unless they would cross a multiple of the size of *T*. Then it begins at that multiple. Bits are counted from the low bit of the first octet. A bit-field without a name takes its bits, but not the alignment of its type, and one of width 0 ends the unit.

**Which octets are touched.** Writing a bit-field reads and writes only the octets that hold some of its bits. So a member next to it is safe from it, as C11 §3.14 asks.

**Octets that nobody wrote.** A tryte of memory may hold any of 19 683 values, and `LO8U` faults on one outside 0 … 255 ([spec §6.9](../../spec/06-binary-extension.md#69-octet-loads-and-stores)). In C, though, a structure may be passed with a member that has no value yet, and a bit-field may be written before its neighbors. In these two cases the compiler reads trytes with `LT` and keeps 8 bits, so that nothing faults.

**`const` is checked.** Changing a `const` object is an error: by assignment, by `++` or `--`, through a pointer to `const`, or as a whole when a member is `const`. A conversion that loses the `const` of what a pointer points to is a warning, as one between different pointers already is.

A structure value that initializes a static object may be a compound literal of constants, as in GNU C. `#pragma` is ignored.

## Alternatives considered

### Bit-fields of trits

`__tword a:3` could take 3 trits of a word. It is a pleasant idea for a ternary machine. But a structure would then mix fields counted in bits, in octets, with fields counted in trits, in words. Nothing asks for it yet, and it can be added without changing this.

### Bit-fields in whole words

A field could begin a new unit whenever the type changes, as in Microsoft's compilers, or units could be packed 32 bits to a tryte triple. Either would break the reason that `long` takes 8 trytes here ([ADR-0015](0015-c-data-model.md)): a structure is laid out as on Linux, so files and messages can be shared.

### An error for a lost const

C asks only for a message, and old programs lose `const` often. They would need changes to run here. This system's own sources give no warning.

## Consequences

- 900 random structures with bit-fields and unions behave as Clang compiles them, octet by octet, and 6000 random initializers give the same values. These programs are not in the repository; the tests in `tricc/tests/programs.rs` keep the cases that matter.
- `long` bit-fields narrower than `int` keep the type `long` in expressions, as C11 §6.3.1.1 reads. GCC and Clang each do something else.
- An enumerated type is `int` (spec §11.1), so an `enum` bit-field that is just wide enough reads its largest values as negative.
- Passing a structure of at most 8 octets by value costs four instructions for each octet, where one load took four octets before.
- Not there yet: `_Generic`, `_Alignas`, `_Atomic`, arrays of variable length, and structures through `va_arg`.
- TObjC writes C, and can use these through C headers. Its own syntax does not change.
