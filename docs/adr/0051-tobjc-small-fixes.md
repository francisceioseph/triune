# ADR-0051: Allow `try` in a branch of `?:`, follow C element types, give functions C names of their own, and make initializers public

- **Status:** Proposed
- **Date:** 2026-12-12
- **Affects:** TObjC (`tobjc/language.md`), `tobjc`

## Context

Writing the M10 userland turned up four rough edges in TObjC. Each forced a detour that the language could avoid.

| What | What happened |
|---|---|
| `int y = c ? try f() : 0;` | Error: "`try` must begin a statement". Code wrote an `if` with two assignments. |
| `"\(pids[n - 1])"` | Error: "a value whose type the compiler does not follow". The element of a C array had no type, so interpolation could not describe it. |
| `func read(…)` in `sort.to` | The C compiler rejected the program: the function was emitted as the C function `read`, which `<unistd.h>` declares with other types. It was renamed `gather`. |
| `public class TODate { init(…) }` | Another module could not create a `TODate`. Its initializer was internal, as every member without `public` is. |

## Decision

1. **`try` in a branch of `?:`.** A `try` (or `try?`, `try!`) MAY begin a branch of a conditional that is the whole value of a declaration of one variable, an assignment or a `return`. The compiler rewrites the statement so that only the chosen branch runs:
   - `return c ? try a : b;` becomes `if (c) return try a; else return b;`;
   - `x = c ? try a : b;` becomes `if (c) x = try a; else x = b;`. The left side MUST be a variable or a property, since it is written twice;
   - `T x = c ? try a : b;` becomes `T x = 0;` followed by that `if`.

   A `try` deeper in an expression is still an error.
2. **C element types.** A variable declared with `*` or with array dimensions has the C pointer type its declaration spells, an array decaying to a pointer. `a[i]` and `*p` have the type pointed to. `void *` and object pointers stay untyped.
3. **C names of functions.** A function `f` of module `M` is the C function `TO_fn_M_f`. `main` keeps its name. Calls, function values and the declarations of imported functions use the new name, and the interface (`.toi`) does not change.
4. **Public initializers.** An initializer written with no word of visibility is public. In a class that is not public, the class itself keeps it out of the interface. `internal init` and `private init` keep it in its module.

## Alternatives considered

### Lower `try` in any expression

`try` could be lowered wherever it appears, with temporaries for everything evaluated before it. ADR-0037 limited `try` to the start of a statement so that the lowering stays a simple test after a call. A branch of `?:` keeps that shape, since each branch becomes a statement of its own.

### Prefix only the functions that clash

`tobjc` does not read the C headers a module imports, so it cannot know which names clash. A prefix on every function is simple and always safe.

### Make every member of a public class public by default

That would turn ADR-0032's rule around: a class could no longer keep a helper method internal without saying so. Initializers are different. A public class whose initializers are all hidden cannot be created outside its module, which is rarely what its author wants.

## Consequences

- The four detours of M10 are no longer needed.
- C code that called a TObjC function by its TObjC name must use `TO_fn_M_name`. No code in the repository did.
- The C that `tobjc` writes is a little longer: an `if` for each conditional `try`.
- `language.md` changes in §3, §4.5, §5.4 and §6. `tobjc/tests/lower.rs` checks each fix, and `tricc` compiles a module with a function named `read` that includes `<unistd.h>`.
