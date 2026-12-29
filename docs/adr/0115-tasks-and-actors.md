# ADR-0115: Tasks end with their scope, and actors run one method at a time

- **Status:** Accepted
- **Date:** 2026-12-27
- **Affects:** [tobjc/language.md](../../tobjc/language.md), the runtime `libtobjc`, the kit

## Context

Programs have threads ([ADR-0114](0114-threads.md)), and `<pthread.h>` to use them: a thread that nobody waits for, a lock that is forgotten, and an object that two threads change. Forty years of such programs have shown what goes wrong. Three ideas came out of them:

- a task belongs to a scope, which does not end before it, so nothing runs unseen (structured concurrency);
- an object that threads share guards itself, so a lock cannot be forgotten (actors and monitors);
- the compiler knows what may go from one thread to another.

[ADR-0030](0030-triune-objective-c.md) left `async`, `await` and actors for later. The runtime also was written for one thread: counts of references, the cache of methods, weak references and the error being thrown.

The project owner delegated this phase, and reviewed the decision on 2026-12-28.

## Decision

**`async T x = e;` starts a task** that computes `e` in a thread of its own. `await x` waits for it and gives the result. When the scope of `x` is left, in any way, a task that nobody awaited is cancelled and waited for. An error that the task threw appears at `try await x`.

**Cancelling is asking.** `TOTask.isCancelled()` tells a task that it, or one that waits for it, was cancelled. Nothing is stopped by force.

**`await` blocks its thread.** A function that awaits is a function like any other: there are no two kinds of function, one of which cannot call the other.

**An `actor` is a class whose methods run one at a time** in each object. A message to it from outside needs `await`. A method that awaits something lets go of its actor meanwhile, and takes it again before it goes on. So two actors that send to each other do not stop for ever, and what a method knew about its fields before an `await` it must look at again after it.

**The lock is in the method, not in the message.** Every method of an actor begins by entering it. A message through `id`, or through a protocol, is therefore as safe as one that the compiler sees, though it needs no `await`.

**What tasks share cannot change.** An `async` closure, `async { (…) -> R in … }`, may run in any thread. It captures only what is *shareable*: numbers, classes, `TOString`, `TONumber`, objects of a `frozen class`, `TOFrozenArray` of these, actors and other `async` closures. The same holds for what goes into an actor and comes out of it. The fields of a `frozen class` are set in its initializers and never after. The compiler checks all this.

**The result of a task may be of any type.** The task has ended when its result is read, so only one thread has it.

**The runtime pays when there is a second thread.** The C library notes it in the record of each thread. Until then a count of references changes with a load and a store, and after it with `LR.W` and `SC.W`. The cache of methods is read without a lock: an entry gets its implementation before its selector, and a class its larger table before the size of it. This rests on the sequential consistency of [spec §3](../../spec/03-memory-model.md).

**`tp` points to what the runtime needs:** the error being thrown, the actor whose method runs and the task.

## What the compiler does not see

It checks what a closure *names*. A function that a task calls may still use a variable of its module, or C code with state of its own, and two tasks that do so race. An error that crosses from an actor may be of a class whose objects change. Checking these needs an annotation on every function; for now the language definition tells programmers.

## Alternatives considered

### Functions that stop and go on, on few threads

Swift, C# and Rust cut an `async` function in pieces, so that ten thousand of them wait with a handful of threads. Then every function is of one of two kinds, and the compiler turns one into a machine of states. Triune runs tens of tasks and not thousands, and a thread that waits costs it only memory. Real stacks also show in a debugger as what they are.

### Queues, as in Grand Central Dispatch

A queue takes a closure and nobody waits for it. It is what NeXTSTEP's children chose, and what Swift later put scopes around: errors have nowhere to go, and nothing says when the work has ended.

### A lock in the language, `@synchronized`

Objective-C has it. It guards what the programmer remembers to guard, and two objects that lock each other stop.

### Locks that an actor keeps while it awaits

Then what a method knows stays true, and two actors that send to each other stop for ever. That error shows only when both do it at once, so the other choice is the kinder one. The project owner confirmed it in the review.

## Consequences

- Positive: a program uses several harts with one word, and cannot forget to wait.
- Positive: views need no lock. They are not shareable, so no task names them; `perform(_:then:)` of an application runs work apart and brings the result back to the loop.
- Negative: a task is a thread, with its 29 pages and thousands of instructions to begin and end it. It is for work that takes milliseconds.
- Negative: `TOArray` cannot be shared, and must be copied into a `TOFrozenArray`.
- Negative: old tables of the method cache stay in memory once there are threads.
- Negative: each retain and release asks whether there is a second thread, two instructions that a program without one pays too. A loop in `sh`, which retains much, takes 8 % more; `ls`, `sort` and the desktop 1 to 3 % at most.
- Neutral: `await` and `async` are words only where they can be, so programs that use them as names still compile.
