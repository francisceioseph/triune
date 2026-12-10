# ADR-0038: Interpolate values into string literals with `\( … )`, described by the runtime

- **Status:** Accepted
- **Date:** 2026-12-10
- **Affects:** `tobjc/` (language definition, lexer, parser, lowering, runtime)

## Context

TObjC builds messages by chaining `appending`, and turns a number into text by boxing it:

```
TOFile.standardError().write("sh: process ".appending(#(pid).description()).appending(": segmentation fault\n"));
```

The utilities of M6 and M7 are full of such chains, and `sh`, which M8 moves to TObjC, writes many more. [`language.md`](../../tobjc/language.md#54-literals) left string interpolation, `"\(x)"`, for later.

## Decision

### The literal

- In a string literal, `\(` starts an expression, which ends at the `)` that matches it: `"pid \(pid): \(name)"`. The expression may hold parentheses and literals of its own, strings included.
- A string with an expression in it is no longer immortal: it is a new `TOString`, owned by whoever takes it, as a message's result is.
- `\\(` is a backslash followed by `(`, as before.

### What describes a value

| Type of the expression | Text |
|------------------------|------|
| an object, a class or a protocol type, optional or not | its `description()`; `nil` for nil |
| an integer type: `char`, `short`, `int`, `long`, signed or not, `size_t`, `trit`, `tryte`, `tword` | the number in decimal |
| `bool` | `true` or `false` |
| `tribool` | `true`, `unknown` or `false` |
| a C string, `char *` or `const char *` | its text; `(null)` for NULL |

Any other type, a `double` or a structure for example, is an error that says to convert it.

### Lowering

The runtime joins the parts:

| Function | Does |
|----------|------|
| `id to_interpolate(long n, ...)` | a new string of the `n` strings that follow, joined; nil gives `nil` |
| `id to_string_of_long(long n)` | a new string of `n` in decimal |
| `id to_string_of_tribool(long t)` | a new string of `true`, `unknown` or `false` |
| `id to_string_of_cstring(const char *s)` | a new string of `s` |

`"n = \(n), s = \(s)"` becomes

```c
to_interpolate(4, ((id)&TO_str_M_0), (TO_tmp_0 = to_string_of_long((long)(n))),
               ((id)&TO_str_M_1), (TO_tmp_1 = ((id (*)(id, SEL))to_msgSend)(s, TO_sel_description)))
```

The text between expressions stays immortal literals. Each description is owned, kept in a temporary, and released at the end of the statement, as ARC releases any owned argument ([ADR-0034](0034-tobjc-arc.md)).

## Alternatives considered

### Lower to a chain of `appending`

The compiler would emit `a.appending(b.description()).appending(…)`. Each step makes a string that the next one copies, so a string of `n` parts copies its text `n` times. One call of the runtime copies it once.

### Format strings, as `printf`

`TOString(format: "%ld", n)` would need variadic methods, which TObjC does not have, and the format and the arguments could disagree. Interpolation puts each value where it is shown, and the compiler checks its type.

### `description` for every value

Boxing integers as `TONumber` and sending `description` would work, at the cost of an object for each number. The runtime writes the decimal digits directly.

## Consequences

- Messages read as they are printed: `"sh: process \(pid): segmentation fault\n"`.
- An optional that holds nil shows as `nil`, where Swift writes `Optional(…)` and warns: in a message, nil is what the reader needs to see.
- An interpolated string costs one allocation, plus one for each value that is not an immortal string already.
- `"\("` inside a literal changes meaning: a program that wrote `\(` as text must now write `\\(`. No module of the repository did.
- The lexer reads literals inside literals, so an unbalanced `\(` is reported as an unterminated string.
