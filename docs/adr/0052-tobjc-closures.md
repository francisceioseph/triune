# ADR-0052: Closures in TObjC, which capture by value

- **Status:** Accepted
- **Date:** 2026-12-16
- **Affects:** TObjC (`tobjc/language.md`), `tobjc`, `libtobjc`, the Foundation

## Context

TObjC had no way to pass a piece of code. A C function pointer carries no data, so `sort.to` ordered its lines with a method of the element class and kept the `-n` flag in a global variable. A collection could be sorted in only one order. Target and action in the text user interface waited for the same feature.

Objective-C has blocks and Swift has closures. Both capture variables by reference unless told otherwise: a captured variable moves to the heap, where the function and the closure share it.

## Decision

1. **Types.** `(A, B) -> R` is the type of a closure that takes an `A` and a `B` and gives an `R`. `((A) -> R)?` may hold `nil`. A function type is an object type: ARC counts its values, and a property, an array element or an `id` may hold one. A closure may be stored into another function type only if the types are equal, where `id` matches any object type.
2. **Literals.** `{ (a: A, b: B) -> R in … }`. The parameters MUST be written with their types. Without `-> R`, the closure gives no value. `return` leaves the closure.
3. **Calls.** `f(a, b)`, where `f` is an expression of a function type. Arguments take no labels, and their number and types are checked. A `T?` MUST be bound first, with `guard let`.
4. **Captures are by value.** A local variable or parameter that the body names is copied when the literal is evaluated. Later changes of the variable are not seen by the closure. The closure cannot assign to a captured variable or take its address: that is an error.
5. **Objects.** A captured object is retained, and released when the closure is freed. A variable that is already `weak` or `unowned` is captured as such.
6. **`self`.** Naming `self`, or an instance variable, captures `self`. Assigning to an instance variable is allowed, since it changes the object and not the capture. `super` in a closure is an error.
7. **Capture lists.** `{ [weak self, weak x] (…) in … }` captures objects weakly. Inside, each is a `T?` that becomes `nil` when its object is freed. Instance variables cannot be named through a weak `self`; `guard let me = self` binds it first.
8. **Errors.** A closure cannot throw yet. An error in its body MUST be caught there.
9. **The runtime.** A closure is an instance of the class `TOClosure`, which `libtobjc` defines in C:

   ```c
   struct TOClosure {
       struct TOObject base;
       void *fn;                  /* R fn(id closure, A a, B b) */
       void (*drop)(id closure);  /* releases the captures, or NULL */
   };
   ```

   For each literal, `tobjc` writes a structure that begins with a `struct TOClosure` and goes on with the captures, the function, `drop`, and a function that creates the object. A call goes through `fn`, with the closure as the first argument; no message is sent. A literal that captures nothing is one static object that is never freed.
10. **The Foundation.** `TOArray` gains `sort(by:)`, in place, and `sorted(by:)`, a copy. Both take a `(Element, Element) -> trit`, so `<=>` writes most orders. The sort is a merge sort, and equal elements keep their order. `sorted()` uses it too.

## Alternatives considered

### Capture by reference

It lets a closure count or accumulate in a local variable. It also needs boxes on the heap for the variables, and every function that shares one must reach it through the box. A copy costs nothing beyond the store and has no surprises about when a value is read. A program that needs shared state has objects, which a closure does share.

Because assignments to captures are errors now, capture by reference could be added later without changing what existing programs mean, if it were marked, for example in the capture list.

### A generated class for each literal

Each literal could be a class with its captures as instance variables. A class and its metaclass take 20 words of metadata, and its `dealloc` needs a table of methods. One class with a `drop` pointer does the same with one word per object.

### Infer the types from the context

Swift lets `{ $0.length < $1.length }` stand for a whole closure. That needs the expected type to flow down into expressions, which `tobjc` does not do: it finds types from the leaves up. Writing the types keeps the compiler simple and the examples explicit. Inference may be added later.

## Consequences

- `sort` takes its order from a closure that captures `-n` and `-r`, and has no global variable. It is now O(n log n).
- A closure stored in a property of an object that it captures is a cycle, as in Swift. `[weak self]` breaks it.
- An array in C is captured as a pointer to its first element, so a closure that outlives the function must not use it.
- `language.md` gains §5.6 and changes in §2.2, §7 and §8.
- `tobjc/tests/lower.rs` checks the C and the errors. `os/tests/objc/closures.to` runs on Triune OS, with captures of scalars, objects and `weak self`, and ends with no object alive.
