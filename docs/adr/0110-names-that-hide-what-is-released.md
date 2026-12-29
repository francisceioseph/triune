# ADR-0110: Refuse a variable that hides one still to be released

- **Status:** Accepted
- **Date:** 2026-12-27
- **Affects:** Triune Objective-C ([tobjc/language.md](../../tobjc/language.md) §7 and §6)

## Context

The compiler releases the objects of a scope where the scope is left ([ADR-0034](0034-tobjc-arc.md)), also before a `return` in the middle of inner scopes. It wrote the names of the variables as the program has them. So this lost a reference each time:

```objc
guard let v = first else { return; }
while (true) {
    guard let v = next else {
        return;          // released the inner v twice, and the outer one never
    }
}
```

The inner `v` was nil here, so nothing broke, and a test that counts objects found it by chance. If the inner variable is a number, the compiler released that number as an object. The body of a `defer` had the same fault: it ran with the inner variables of the place that left the scope.

## Decision

A local variable MUST NOT have the name of one in an outer scope of the same function that holds an object, or that a `defer` there names. The compiler says so, at the inner variable. Others may still be hidden, as in C.

## Alternatives considered

### Give the inner variable another name in the C

The program would not change. But the names are written at many places of the compiler, a debugger would show names that the program does not have, and a variable that hides another is seldom meant.

## Consequences

- Positive: a fault that lost memory, or could stop a program, cannot be written.
- Negative: programs that did this must change a name.
