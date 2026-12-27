# Tutorial 2: Work for three harts

**Status:** Draft

This chapter makes a program that computes on several harts at once, and shows what goes wrong with that and how [Triune Objective-C](../../tobjc/language.md) says so before the program runs. It takes about half an hour. You need this repository, and an editor on the host.

A **hart** is a processor of its own: it has its registers and its program counter, and shares the memory with the others. `tos run` starts a machine with three, and `--harts` changes that ([os/README.md](../../os/README.md)).

## 1. One after the other

Write this in `os/user/bin/primes.to`. `tos` builds every program that it finds there.

```
module Main;

import Foundation;
import System;
cimport "stdio.h";

func primes(_ from: int, _ to: int) -> int {
    int found = 0;
    for (int n = from; n < to; n++) {
        int d = 2;
        while (d * d <= n && n % d != 0) {
            d++;
        }
        if (n > 1 && d * d > n) {
            found++;
        }
    }
    return found;
}

func main() -> int {
    long start = TOProcessInfo.now();
    int all = primes(0, 90000);
    printf(c"%d primes: %d ms\n", all, (int)(TOProcessInfo.now() - start));
    return 0;
}
```

Then start the system, and type `primes`:

```bash
cargo run --release -p tos -- run
```

There are 8713 primes below 90 000. On a machine with three harts, where a million instructions take a second, the program needs 18.1 s. Your host is faster than that, so your numbers are smaller. What counts here is one number beside another.

Two harts had nothing to do. More harts do not make a program faster. They only let it do more than one thing.

## 2. Two tasks

A **task** is a call that runs beside the rest. Put `async` before a declaration, and `await` where you need the value:

```
    async int low = primes(0, 45000);
    async int high = primes(45000, 90000);
    int all = await low + await high;
```

This takes 11.2 s, and not half of 18.1 s. The first task ends long before the second, since a large number has more divisors to try. From then on one hart works, and two wait.

Try to leave out an `await`: the compiler does not take `low` for an `int`. Try to leave out both, and return. The program still waits, for a task ends with the block that began it. No task runs where nobody sees it.

## 3. More tasks than harts

If the parts are unequal, make them smaller. Nine tasks share three harts, and when one ends another goes on. How many there are is known only when the program runs, so they go into a group:

```
    TOTaskGroup<TONumber> group = TOTaskGroup();
    for (int i = 0; i < 9; i++) {
        int from = i * 10000;
        group.add(async { () -> TONumber in
            return TONumber(long: primes(from, from + 10000));
        });
    }
    int all = 0;
    TOArray<TONumber> found = group.results();
    for (int i = 0; i < found.count(); i++) {
        all += (int)found.at(i).longValue();
    }
```

| Way | Three harts | One hart |
|-----|------------:|---------:|
| one after the other | 18.1 s | 18.5 s |
| two tasks | 11.2 s | 18.9 s |
| nine tasks | 6.6 s | 19.6 s |

Nine tasks on three harts are 2.7 times as fast. On one hart they are a little slower: each needs a stack, and the kernel goes from one to the next. So a task is for work of milliseconds, not for a sum of two numbers.

`results()` gives what the tasks returned in the order in which you added them, whichever ended first. The program says the same each time, and on any number of harts.

## 4. What they must not share

Now let every task add what it found to a list of all:

```
    TOArray<TONumber> seen = TOArray();
    …
        group.add(async { () -> TONumber in
            int n = primes(from, from + 10000);
            seen.add(TONumber(long: n));
```

The compiler answers:

```
error: `seen` is a `TOArray<TONumber>`, which this task and the code around it could
change at once: give it a number, a `TOString`, a `TOFrozenArray`, an object of a frozen
class, an actor or an `async` closure (ADR-0115)
```

Think of what would happen. To add to a list is to read how many it has, to write the new one after them, and to write that there is one more. If two tasks read `3`, both write in the same place, and one number is lost. It would go well a thousand times, and then once it would not. In C such a program compiles, and in the years since 1970 much time went into finding that one time.

## 5. An actor

What tasks do share is an object that takes one message at a time:

```
actor Total {
    private int sum;

    func add(_ n: int) {
        sum += n;
    }

    func result() -> int {
        return sum;
    }
}
```

Make a `Total total = Total();` before the loop, write `await total.add(n);` in the task, and `await total.result()` at the end. The word `await` says that the sender may have to wait for its turn. Inside the actor there is nothing to guard: `sum` is private, and only one task is in there.

This is the monitor of the 1970s, with a compiler that knows who is outside. The program takes as long as before, for the tasks meet nine times in seconds. If they met at every number, they would mostly wait for each other. Share little, and seldom.

## 6. A window that answers

A program with a window reads the keys and the mouse in one loop. If it counts primes there, the window is dead until it ends. `perform(_:then:)` runs the work in a task, and brings the result back to the loop:

```
    program.perform(async { () -> id in
        return rows(cx, cy, k, top);
    }, then: { [weak self] (made: id) in
        self?.take((TOImage)made, top: top);
    });
```

This is from *Fractal*, in the menu *Open* of the Workspace. Its source is [Fractal.to](../../os/user/apps/Fractal.app/Fractal.to). Nine tasks draw nine strips of the Mandelbrot set. Click on the picture while it is drawn: the tasks of the old picture are cancelled, which they notice at their next row, and then new ones begin.

Only the second closure changes the window. The first cannot: a view is not something that tasks may share, and the compiler says so.

*Fractal* also counts in ternary. Its points are 3⁻⁴ apart, and each click brings them three times nearer: one more trit after the point. With `double` the first division by 3 would already round ([chapter 13 of the specification](../../spec/13-ternary-reals.md)).

## What to try

- Start the system with `--harts 9`, and with `--harts 1`. How many tasks are the best for nine harts?
- Cut the primes into parts that take equally long, instead of parts of equal length.
- Open *Monitor* beside *Fractal*, and look at the use of the processor.
- Read [ADR-0115](../adr/0115-tasks-and-actors.md) for what was chosen and what was left out, and [ADR-0112](../adr/0112-harts-that-take-turns.md) for why a run on three harts still repeats exactly.
