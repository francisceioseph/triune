# ADR-0037: Throw `TOError` objects through a slot of the runtime, mark each throwing call with `try` at the start of a statement, and run `defer` blocks on every exit

- **Status:** Accepted
- **Date:** 2026-12-10
- **Affects:** `tobjc/` (language definition, compiler, runtime, Foundation), `os/user/lib/to/System.to`, `os/user/bin/*.to`, [ADR-0036](0036-tobjc-system-layer.md)

## Context

[ADR-0030](0030-triune-objective-c.md#scope-of-the-first-version) left `throws`, `do`/`catch` and `defer` out of TObjC's first version: typed errors, as in Swift, need enumerations with payloads and pattern matching, which TObjC does not have.

M6 then wrote the utilities of Triune OS in TObjC over a system layer ([ADR-0036](0036-tobjc-system-layer.md#2-errors-t-and-toerrorlast)) that reports errors as C does: a failed operation returns `nil` or `false`, and `TOError.last()` says why. Every utility repeats the same lines to build its message:

```
TOString why = TOError.last()?.description() ?? "error";
TOFile.standardError().write("cat: ".appending(name).appending(": ").appending(why).appending("\n"));
```

Nothing makes a program check for the error, and the error travels apart from the call that failed. [ADR-0033](0033-tobjc-userland.md) also waits for `throws` before `sh` moves to TObjC.

The constraints:

- `tobjc` emits Tri-C, one C expression for each TObjC expression. A C expression cannot jump.
- Tri-C has no `setjmp` or `longjmp`.
- A Triune OS process has one thread.
- ARC ([ADR-0034](0034-tobjc-arc.md)) already emits, at each `return`, `break` and `continue`, the releases of the scopes it leaves.

## Decision

### 1. `defer`

```
TOFile f = try TOFile.reading(path);
defer { f.close(); }
```

- `defer { … }` runs its block when the scope that holds it is left: at its end, or by `return`, `break`, `continue` or a thrown error.
- The blocks of a scope run last first. They interleave with the releases of the scope's strong locals, which also run last first: a block sees every local declared before it.
- The block cannot be left: `return`, `break` and `continue` that would leave it, `goto` and labels inside it, are errors. A loop inside it may `break` and `continue`. Once `throws` exists, an error that would escape it is an error too; `try?` and a complete `do`/`catch` are allowed.
- A `defer` directly in the body of a `switch` is an error, as a strong local there is: a `case` could jump past it.
- `goto` is an error in a function with a `defer`, as in one with strong locals ([ADR-0034](0034-tobjc-arc.md#what-a-to-file-may-no-longer-write)).

**Lowering.** Each scope of a function keeps a list of *exits*: the release of each strong local, and the body of each `defer`, lowered where the `defer` stands. Leaving the scope emits the list, last first, as the releases were emitted before. The C repeats a `defer` body at each exit.

### 2. Errors are `TOError` objects

- `TOError` becomes a class of the Foundation: `init(message:)`, `message() -> TOString`, `description()`, and `report(program: TOString)`, which flushes standard output and writes `program: description` and a new line to standard error.
- Only a `TOError`, or an instance of a subclass, can be thrown. A program declares its own kinds of error as subclasses. There are no enumerations.

### 3. Throwing

- `func f(…) throws -> T` declares a function, a method or a method of a protocol that may throw. `throws` is part of its type: an override, an implementation of a protocol's method and every class that answers a selector sent to `id` MUST agree on it. A method that does not throw cannot override one that does, as Swift allows: one rule for every case is simpler to state and to check. Interfaces (`.toi`) print and read it.
- An `init` cannot throw: *Later*. A class that may fail to make an object gives a `class func` instead.
- `main` cannot throw: *Later*.
- `throw e` throws `e`, a `TOError`. It MUST be inside a function that `throws`, or inside a `do` that catches it.

### 4. Calling: `try` at the start of a statement

A call to something that throws MUST be marked `try`, and `try` MUST begin one of these statements:

| Statement | Example |
|-----------|---------|
| an expression | `try f.close();` |
| a declaration | `TOFile f = try TOFile.reading(p);` |
| an assignment | `f = try TOFile.reading(p);` |
| `return` | `return try f.read(max: 512);` |
| `guard let` | `guard let line = try f.readLine() else { break; }` |

- The expression after `try` holds one throwing call, its outermost one. Its arguments cannot throw. A chain that throws twice is written as two statements.
- A `try` whose expression holds no call that throws is an error, where Swift warns: `tobjc` has no warnings, and a needless `try` misleads the reader.
- `try? e` gives `T?`: `nil` if `e` throws, and the error is released. It is allowed in the same places.
- `try! e` gives `T`. If `e` throws, the program writes `fatal error: ` and the error's description to standard error, and aborts.

### 5. Catching

```
do {
    TOFile f = try TOFile.reading(path);
    …
} catch let e as TOSystemError {
    e.report(program: "cat");
} catch let e {
    …
}
```

- The `catch` clauses are tried in order. `catch let e as C` takes an error of class `C` or a subclass, and binds it as a `C`; `catch let e` takes any error; `catch` takes any without a name.
- Without a clause that takes any error, an error that no clause takes goes on, and the `do` MUST then be in a function that `throws` or in another `do`.
- A `do` whose body has no `try` or `throw` that reaches its clauses is an error: they would never run. An error caught by a `do` nested in the body does not count.

### 6. Lowering: a slot of the runtime

The error travels in one variable of the runtime, as Swift's travels in a register:

| Function | Does |
|----------|------|
| `id to_error` | the error being thrown, owned; 0 when there is none |
| `to_throw(id owned)` | stores the error in `to_error` |
| `id to_caught(void)` | returns `to_error`, owned, and sets it to 0 |
| `_Bool to_is_kind(id obj, Class cls)` | whether `obj` is an instance of `cls` or of a subclass |
| `void to_fatal_error(void)` | writes `fatal error: ` and the description of the error in `to_error` to standard error, and aborts: what `try!` calls |

- A function that throws stores its error and returns the zero of its result type. Signatures, `to_msgSend` and the ABI of [ADR-0031](0031-tobjc-runtime-abi.md) do not change.
- After the call of a `try`, the result goes into a temporary, and the slot is tested:

  ```c
  TO_tmp_0 = call;
  if (to_error) {
      /* release the statement's temporaries, then the exits of the scopes left */
      goto TO_catch_1;            /* inside a do; outside one: return the zero of the type */
  }
  x = TO_tmp_0;
  ```

  The target of the statement is written after the test, so a failed call leaves it as it was. An object waits in a temporary `TO_tmp_<n>`, a scalar in `TO_val_<n>`, of its own C type.
- `try?` tests the slot and releases the error, `to_release(to_caught())`; the result is already zero. `try!` calls `to_fatal_error()`.
- A `do` becomes its body, a jump past the clauses, `goto TO_done_<n>`, then the label `TO_catch_<n>`, where `id TO_err = to_caught()` is tested with `to_is_kind` by each clause in order. An error that no clause takes is thrown again with `to_throw(TO_err)`, and goes where an error at the `do` would go.
- The jump to a `catch` leaves its scopes the way `break` does, running their exits first. It is the compiler's own `goto`, so the rule of [ADR-0034](0034-tobjc-arc.md) against `goto` does not apply to it.
- When processes have threads, `to_error` becomes a variable of each thread, as the reference counts change to atomic instructions ([ADR-0030](0030-triune-objective-c.md#reference-counts)).

### 7. The system layer

This section replaces section 2 of [ADR-0036](0036-tobjc-system-layer.md#2-errors-t-and-toerrorlast).

- `TOSystemError`, a subclass of `TOError` in `System`, holds `readonly int code`, an errno value, and `readonly TOString? name`, what the error is about: a path, a process id. Its `message()` is `strerror`'s; its `description()` is `name: message`, or the message alone.
- Every operation of the layer that failed with `nil` or `false` throws instead: `TOFile.reading`, `writing` and `appending` return `TOFile`; `read(max:)` returns `TOData`, empty at the end of the file; `readLine()` returns `TOString?`, `nil` at the end; `write` and the operations without a result return nothing.
- A `TOFile` keeps the path it was opened from, so that the errors of its reads and writes name it. The standard files have none, nor do `TOPath.current()` and `TOProcess.systemNames()`. `TOProcess.kill` names the process id.
- Writing to standard output or standard error throws too. A program that ignores those errors, as C programs do, writes `try? out.write(s);`.
- `TOError.last()` is removed.
- The utilities catch errors in `main` and report them with `report(program:)`. Their output, exit status and error messages stay those of [ADR-0036](0036-tobjc-system-layer.md#6-what-moves-and-what-stays-in-c), with two exceptions on read errors, which no test reaches: `cp` reports one, where it stopped without a message, and `grep` reports one and exits with 2, where it took it for the end of the file. `cat` and `wc` keep naming standard input as before, by writing their message with `e.message()`.

### Steps

| Step | Content |
|------|---------|
| M7a | this ADR; `defer` |
| M7b | `TOError` in the Foundation; `throws`, `throw`, `try`, `try?`, `try!`, `do`/`catch`; the runtime functions |
| M7c | `TOSystemError` and the system layer's operations that throw; the utilities rewritten with them |

Each step is its own commit.

In M7b, `System` kept `TOError.last()`, in an extension of the Foundation's `TOError`, returning a `TOSystemError` that held only the code, so that the utilities kept working until M7c rewrote them. M7c removed it.

## Alternatives considered

### Enumerations with payloads, as in Swift

`IOError.notFound(path:)` would need a new kind of type, its layout in C, and pattern matching in `catch`. Subclasses of `TOError` give the same choice by kind with the classes TObjC has, and `catch … as` reuses the class test.

### Any object may be thrown, as with Objective-C's `@throw`

A `catch` would receive an `id` and test its class by hand. A common base class gives every error a `description` and `report`.

### An error out-parameter, as `NSError **`

Every function that throws would take one more parameter. A send to `id` would have to know it, and the hidden parameter would change the C of every call. TObjC has no address of an object variable that ARC counts ([ADR-0036](0036-tobjc-system-layer.md#an-error-out-parameter-openpath-error-e)).

### `setjmp` and `longjmp`

Tri-C has neither, and a jump across frames would skip the releases that ARC inserts.

### `try` anywhere in an expression

`f(try g(), try h())`, as Swift allows, needs the compiler to split expressions into statements before it emits C, so that a failed call can jump. That is a rewrite of the lowering. Requiring `try` at the start of a statement keeps the C one statement per statement, which a reader can follow.

## Consequences

- An error can no longer be ignored by accident: a throwing call without `try` does not compile.
- The utilities report errors in one line each, and the repeated lines of M6 go.
- Every `try` costs a load and a branch after the call, and every function that throws a store before it returns.
- The C repeats a `defer` body at each exit of its scope: a long body with many exits makes the C longer.
- A chain of throwing calls takes one statement per call.
- Programs grow, measured with `tos::program` on 2026-12-10. `TOError` in the Foundation and the runtime's functions add about 3 200 octets to every TObjC program: after M7b, one with an empty `main` goes from 64 924 to 68 084 octets, and `zoo` from 82 182 to 85 336. With the system layer's tests of the slot, each utility grows by 6 000 to 7 800 octets from M6d to M7c: `echo` from 90 732 to 98 482, `wc` from 103 142 to 109 558. All programs of the system disk go from 1 444 518 octets to 1 534 478, 32% of the disk.
- The slot must become a variable of each thread when threads arrive.
- `sh` can move to TObjC once the system layer has `fork`, `exec` and `wait` ([ADR-0033](0033-tobjc-userland.md#migrating)).
