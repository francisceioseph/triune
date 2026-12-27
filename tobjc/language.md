# Triune Objective-C

**Status:** Draft. Decided in [ADR-0030](../docs/adr/0030-triune-objective-c.md) (language and scope), [ADR-0031](../docs/adr/0031-tobjc-runtime-abi.md) (runtime ABI), [ADR-0032](../docs/adr/0032-tobjc-modules-and-types.md) (modules and types), [ADR-0034](../docs/adr/0034-tobjc-arc.md) (ARC), [ADR-0035](../docs/adr/0035-tobjc-ternary-control-and-foundation.md) (ternary control flow, Foundation, generics) and [ADR-0036](../docs/adr/0036-tobjc-system-layer.md) (the methods M6 adds to the Foundation), [ADR-0037](../docs/adr/0037-tobjc-errors-and-defer.md) (errors and `defer`), [ADR-0038](../docs/adr/0038-tobjc-string-interpolation.md) (string interpolation), [ADR-0051](../docs/adr/0051-tobjc-small-fixes.md) (fixes of M12), [ADR-0052](../docs/adr/0052-tobjc-closures.md) (closures), [ADR-0095](../docs/adr/0095-floating-point-in-software.md) (real numbers) and [ADR-0115](../docs/adr/0115-tasks-and-actors.md) (tasks and actors).

Triune Objective-C (TObjC) is an object-oriented language for programs on Triune OS. It keeps Objective-C's model:

- objects are sent messages;
- a message is looked up at run time in the receiver's class;
- a message to `nil` does nothing and gives 0.

It is written with a modern syntax and compiled to Tri-C by `tobjc`.

This document is normative for TObjC. MUST, SHOULD and MAY are used as in [spec/README.md](../spec/README.md). The language is built in phases ([ADR-0030](../docs/adr/0030-triune-objective-c.md#scope-of-the-first-version)), and each section says in which phase it arrives:

| Phase | Adds |
|-------|------|
| F2 | modules, classes, properties, methods, messages, string literals; manual reference counting |
| F3 | non-null types, protocols, extensions, imports between modules, visibility |
| F4 | automatic reference counting |
| F5 | ternary control flow, literals of numbers and collections, the Foundation classes, generics |
| M7 | `defer`; errors with `throws`, `try` and `do`/`catch` ([ADR-0037](../docs/adr/0037-tobjc-errors-and-defer.md)) |
| M12 | closures ([ADR-0052](../docs/adr/0052-tobjc-closures.md)) |
| M29 | `async`, `await`, actors and frozen classes ([ADR-0115](../docs/adr/0115-tasks-and-actors.md)) |

A feature marked *Later* is outside the first version.

## 1. Source files

- **F2.** A module is one file with the extension `.to`, in UTF-8.
- Comments are `//` to the end of the line, and `/* … */`, which may nest.
- A file begins with its module name:

```
module Zoo;
```

- `cimport "stdio.h";` makes the declarations of a C header visible. It becomes an `#include` in the generated C, so the header's functions, types and macros are used as in C.
- **F3.** `import M;` makes the public declarations of module `M` visible ([ADR-0032](../docs/adr/0032-tobjc-modules-and-types.md#1-interfaces)):
  - They are read from `M`'s interface file, `M.toi`, which `tobjc` writes when it compiles `M`.
  - The classes of the modules that `M` imports are known, for their layout and types, but their names cannot be written unless they are imported too.
  - `M`'s extensions apply.
- **F3.** `import M { A, B };` makes only `A` and `B` visible. Each MUST be a public declaration of `M`.
- Modules MUST NOT import each other, directly or not.
- A class name MUST be unique among a program's modules.

## 2. Types

### 2.1 Scalar types

**F2.** The scalar types are Tri-C's ([spec §11.1](../spec/11-c-abi.md#111-data-types)), written as in C (`int`, `long`, `unsigned char`, `char *` …), plus these names:

| TObjC | Tri-C | Values |
|-------|-------|--------|
| `trit` | `__trit` | −1, 0, 1 |
| `tryte` | `__tryte` | one tryte |
| `tword` | `__tword` | one word |
| `bool` | `_Bool` | `false` = 0, `true` = 1 |
| `tribool` | `__trit` | `false` = −1, `unknown` = 0, `true` = 1 (F5) |

- `true` and `false` are `bool`.
- Converted to `tribool`, `true` gives 1 and `false` gives −1.
- **F5.** `unknown` is a `tribool` only, and a keyword.
- **F5.** A `bool` becomes a `tribool` where it is stored: in an initializer, an assignment, an argument or a `return` ([ADR-0035](../docs/adr/0035-tobjc-ternary-control-and-foundation.md#1-ternary-control-flow)).
- **F5.** `trit` and `tribool` are distinct types, although both are a `__trit` in C: one is given for the other only through a cast.

- **M26.** `float` and `double` are C's ([ADR-0095](../docs/adr/0095-floating-point-in-software.md)). A literal begins with a digit, `0.5` and not `.5`, and a point before a letter is that of a message: `1.e5` is one to `1`. A `TONumber` holds an integer.
- **M32.** `__tfloat` and `__tdouble` are those of Tri-C, with its literals, operators and conversions ([spec §11.7](../spec/11-c-abi.md#117-tri-c-extensions), [ADR-0104](../docs/adr/0104-ternary-real-types.md)). A point after a literal that begins with `0t` belongs to it if a trit follows: `0t1.T` is 2/3, and `0t1.x` a message to `0t1`.
- **M32.** An operation or a `c ? a : b` with a real number on one side has the type of the real one, or of the wider one if both are real.

### 2.2 Object types

| Type | Meaning |
|------|---------|
| a class name, such as `Animal` | a reference to an instance of that class or of a subclass |
| `id` | a reference to any object |
| `Class` | a reference to a class |
| `SEL` | a selector |
| `(A, B) -> R` | **M12.** a closure that takes an `A` and a `B` and gives an `R` (§5.6); `((A, B) -> R)?` may be `nil` |
| `id *` | **F5.** a C array of objects, which ARC does not count: the program retains and releases what it stores, as the Foundation's collections do |

- **F3.** An object type is non-null unless written with `?` ([ADR-0032](../docs/adr/0032-tobjc-modules-and-types.md#5-non-null-types)). In F2, every object type could hold `nil`. Code from F2 that stores `nil` in a variable declares it `T?`.
  - `TOString` cannot hold `nil`; `TOString?` can. `nil` is an `id?`. Only object types may be written with `?`.
  - Storing `nil`, or a value of type `T?`, into a `T` is an error, in an initializer, an assignment, an argument or a `return`.
  - A value of class `D` may be stored into a `C` only if `D` is `C` or a subclass. It may be stored into a protocol type `P` only if `D` adopts `P`. `id` takes and gives any object.
  - A non-null object variable MUST have an initializer. Instance variables are not checked: they hold `nil` until an initializer sets them.
  - `e.m()`, `e.p` and `[e m]` are errors when `e` is a `T?`.
  - `e?.m()` and `e?.p` send to `e`, or give `nil` (or 0) if `e` is `nil`. Their type is `R?` for an object result.
  - `a ?? b` gives `a` if it is not `nil`, otherwise `b`, which is evaluated only then. `a` MUST be an object. The type is `b`'s.
  - `guard let x = e else { … }` binds `x` of type `T` from `e` of type `T?`, for the rest of the block, or runs the `else` block. That block MUST end with `return`, `break`, `continue`, `goto`, `abort()` or `exit()`.
  - `C(args)` is never `nil`: the program aborts if memory runs out.
- **F5.** The collections are generic ([ADR-0035](../docs/adr/0035-tobjc-ternary-control-and-foundation.md#4-generics-for-the-collections-only)): `TOArray<Element>` and `TODictionary<Key, Value>`.
  - A type argument is written after the class name: `TOArray<Animal>`, `TODictionary<TOString, TONumber>`, `TOArray<TOArray<TOString>>`. It MUST be an object type without `?`, and a class MUST get as many as it has parameters.
  - Only the module `Foundation` declares type parameters, as in `class TOArray<Element>`. In any other module they are an error: generic classes of other modules are *Later*.
  - In a message, the receiver's type arguments take the place of the parameters: `at(_:)` of a `TOArray<Animal>` gives an `Animal`, and its `add(_:)` takes one. Without type arguments, as in `TOArray`, each parameter is `id`.
  - Storing is invariant in the arguments: a `TOArray<Dog>` is not a `TOArray<Animal>`. `id`, and a missing argument, match any argument, so a `TOArray` and a `TOArray<Animal>` may be stored into each other.
  - Inside the class, a parameter such as `Element` is an object that may receive any message, as an `id`.
  - The arguments are checked at compile time and erased: every element is an `id` in the generated C.

## 3. Declarations at the top level

**F2.** Besides classes, a module may declare:

- **Variables**, as in C: `long count = 0;`. A variable marked `private` is local to the file. As in C, a global is set before the program runs, so a global of an object type MUST start as `nil` or a string literal, and a function sets it otherwise.
- **Functions:** `func name(p: T, …) -> R { … }`. A function is a C function: it is called by its name, with its arguments in order and no labels. Without `-> R` it returns nothing.
- **M12.** In C, a function of module `M` is named `TO_fn_M_name`, so it cannot clash with a C function such as `read` ([ADR-0051](../docs/adr/0051-tobjc-small-fixes.md)). `main` keeps its name. C code that calls a TObjC function uses that name.
- **`main`:** `func main() -> int` or `func main(argc: int, argv: char **) -> int` is the program's entry, as in C.

## 4. Classes

### 4.1 Declaration

**F2.** A class is declared once, interface and implementation together:

```
class Animal : TOObject {
    TOString name;                 // property: ivar _name, name, setName:
    readonly long legs;            // property without a setter
    private long serial;           // a field without accessors

    init(name: TOString, legs: long) {
        super.init();
        self.name = name;
        _legs = legs;
    }

    func speak() -> TOString {
        return "...";
    }

    class func kingdom() -> TOString {
        return "Animalia";
    }

    func dealloc() {
        printf(c"%s leaves\n", _name.cString());
    }
}
```

- The superclass follows the colon. A class without one inherits from `TOObject`.
- A class MUST be declared before a class that inherits from it. Fields, methods and their types may name any class of the module, before it or after.

### 4.2 Properties and fields

**F2.**

- A member `T p;` is a **property**:
  - The class gets an instance variable `_p`.
  - A getter, selector `p`, returns `_p`.
  - A setter, selector `setP:` (with `p`'s first letter in upper case), stores its argument in `_p`.
- `readonly T p;` has no setter.
- `private T f;` is a plain **field**, without accessors, named `f`.
- Instance variables are laid out after the superclass's, in declaration order. **F3.** The runtime places them, so a class of another module can change its own without breaking its subclasses ([ADR-0032](../docs/adr/0032-tobjc-modules-and-types.md#1-interfaces)).
- Inside a method, an instance variable is named directly (`_legs`, `serial`), unless a local variable or a parameter of the same name hides it.
- **F4.** `weak` or `unowned` before the type of a property or field says how it holds its object (§7): `weak Keeper? keeper;`, `private unowned Node root;`. It comes after `public`, `private` and `readonly`.

### 4.3 Methods

**F2.**

- `func m(…) -> R { … }` declares an instance method; `class func` declares a class method.
- A parameter is written `label name: T`, `name: T` (the label is the name), or `_ name: T` (no label).
- The selector of a method follows Swift's rule ([ADR-0030](../docs/adr/0030-triune-objective-c.md#selectors)):

| Declaration | Selector |
|-------------|----------|
| `func count()` | `count` |
| `func add(_ item: id)` | `add:` |
| `func resize(width: tword, height: tword)` | `resizeWithWidth:height:` |
| `func move(to point: id, animated: bool)` | `moveWithTo:animated:` |
| `init(name: TOString, legs: long)` | `initWithName:legs:` |
| `init()` | `init` |

- Inside a method:
  - `self` is the receiver: an instance of the class in an instance method, the class in a class method.
  - `_cmd` is the selector.
- A method declared with the selector of a superclass's method **overrides** it. Its parameter and result types MUST be the same.
- **Initializers:**
  - `init(…)` declares an initializer. It is an instance method that returns `self`: the compiler adds `return self;` at its end, and a `return;` inside it returns `self`.
  - An initializer SHOULD begin by sending `init` (or another initializer) to `super`.
- **`dealloc`:**
  - `func dealloc()` runs when the object's reference count reaches 0.
  - The compiler sends `dealloc` to `super` after its body, so the body MUST NOT do so.

### 4.4 Protocols and extensions

**F3.**

- A protocol lists instance methods that a class promises to implement. `optional` marks those it may leave out. Protocols exist only at compile time ([ADR-0032](../docs/adr/0032-tobjc-modules-and-types.md#4-protocols)):

```
protocol Named {
    func name() -> TOString;
    optional func nickname() -> TOString;
}
class Dog : Animal, Named { … }
```

- `extension C { … }` adds methods and class methods to an existing class, from any module ([ADR-0032](../docs/adr/0032-tobjc-modules-and-types.md#3-extensions)):
  - It MUST NOT add properties or fields, nor declare `dealloc`.
  - An extension method replaces a method of the same selector, of the class or of a superclass, for the class and the subclasses that do not override it ([ADR-0031](../docs/adr/0031-tobjc-runtime-abi.md#lookup)). Its parameter and result types MUST be the same.
  - Two extensions in one program MUST NOT give a class the same selector.
- After the colon of a class, the superclass comes first. If the first name is a protocol, all the names are protocols, and the superclass is `TOObject`.
- A class that adopts `P` MUST have, itself, through a superclass or through an extension, every method of `P` and of the protocols `P` inherits, except the optional ones, with the same types.
- `extension P { … }` gives a protocol's methods default implementations. It MAY add other methods, and it MUST be in `P`'s module. A class that adopts `P` without one of those methods gets the default, compiled for that class.
- `extension C : P { … }` makes an existing class conform to `P`.
- `P` as a type is an object of a class that adopts `P`. Only `P`'s methods, those of the protocols it inherits and those of `TOObject` may be sent to it. An `optional` method MUST be sent in brackets, `[x m]`, or with `?.`, since the object may not implement it. `x.respondsTo(#selector(m))` tells whether it does.

### 4.5 Visibility

**F3.** ([ADR-0032](../docs/adr/0032-tobjc-modules-and-types.md#2-visibility))

- `public` before a class, an extension, a function, a variable, a method, an initializer or a property puts it in the module's interface.
- Other declarations are `internal`: only their own module can name them. A module is one file, so `internal` is also private to the file.
- `private` keeps its meaning of §3 and §4.2.
- **M12.** An initializer written without `public`, `internal` or `private` is public. In a class that is not public, the class itself keeps it out of the interface. `internal init` or `private init` keeps an initializer in its module ([ADR-0051](../docs/adr/0051-tobjc-small-fixes.md)).
- A property that is not public has no accessors outside its module.
- A method cannot name the instance variables of a class of another module, even inherited ones. It uses their accessors.

## 5. Expressions

### 5.1 C expressions

**F2.** Expressions are C's, with Tri-C's operators ([spec §11.7](../spec/11-c-abi.md#117-tri-c-extensions)):

- literals, including `0t` and `0h` literals and character literals;
- `sizeof`;
- casts;
- calls of C functions;
- `.` and `->` on C structures;
- `[]`.

A parenthesized type name followed by an operand is a cast. A parenthesized identifier followed by an operand is also taken as a cast, to a C type.

### 5.2 Messages

**F2.** A message has two spellings, which mean the same:

```
[window resizeWithWidth: 800 height: 600]
window.resize(width: 800, height: 600)
```

- **The dot spelling:**
  - names the selector by the rule of §4.3, from the base name and the labels of the arguments;
  - an argument without a label adds only a colon;
  - `r.m()` sends `m`.
- **A property:**
  - `r.p`, without parentheses, sends the getter `p`;
  - `r.p = v` sends the setter `setP:` with `v`. It is a statement: it gives no value.
- A `.` after an expression whose type is not an object type is C's member access.
- **The receiver:**
  - an object;
  - a class name, for a class method: `Animal.kingdom()`;
  - `super`, which looks the method up from the superclass of the class whose method is running.
- **Static checks:**
  - When the receiver's type is a class, the compiler MUST report an error if neither the class nor its superclasses declare the selector.
  - When the receiver is `id`, the compiler finds the method among the classes it knows. If two methods with that selector have different types, the message is an error.
- **Arguments** are converted to the parameter types, as in a C call.
- **A message to `nil`** gives 0, `false` or `nil` of the result type. A message whose result is a `__tfloat` or a `__tdouble` goes through `to_msgSendReal`, which puts that 0 in `f1`, and is `to_msgSend` for any other receiver.
- **F3.** `#selector(m)`, `#selector(m(a:b:))` and `#selector(m(_:))` are values of type `SEL`: the selector of a method declared with those labels, by the rule of §4.3. `#selector(resize(width:height:))` is `resizeWithWidth:height:`.

### 5.3 Creating objects

**F2.** `C(l: a, …)` creates an instance of `C`: it sends `alloc` to the class, then the initializer whose selector the labels name. `C()` sends `init`. The new object has a reference count of 1, and is owned (§7).

### 5.4 Literals

- **F2.**
  - `"text"` is an immortal `TOString`.
  - `c"text"` is a C string, `const char *`.
  - `nil` is the null object.
  - `true` and `false` are §2.1's.
- **F5.** ([ADR-0035](../docs/adr/0035-tobjc-ternary-control-and-foundation.md#3-literals))
  - `#42` and `#(x + y)` box a number as a `TONumber`: `TONumber(long: x + y)`.
  - `[a, b]` is a new `TOArray` of the objects `a` and `b`; `[]` is an empty one.
  - `["k": v]` is a new `TODictionary` that maps `"k"` to `v`; `[:]` is an empty one.
  - Elements, keys and values MUST be objects that are not `nil`. Each literal makes a new, owned collection, which retains them.
  - `[a, b]` is a `TOArray<C>` when every element has the type `C`, and a `TOArray<id>` otherwise; `["k": v]` follows the same rule for its keys and its values. `[]` and `[:]` have no type arguments (§2.2).
  - After `[`, an expression followed by `,` or `]` starts an array, and one followed by `:` a dictionary; one followed by a name is a message's receiver.
- **M8.** ([ADR-0038](../docs/adr/0038-tobjc-string-interpolation.md))
  - `"pid \(pid): \(name)"` interpolates: `\(` starts an expression, which ends at the `)` that matches it, and the string holds its description. `\\(` is a backslash and `(`.
  - An object is described by its `description()`, `nil` by `nil`; an integer in decimal; **M26.** a `double` or `float` with 15 or 6 digits, or with up to 2 or 3 more if they are needed to tell it from the others; **M32.** a `__tdouble` or `__tfloat` with the fewest digits that give it back; a `bool` as `true` or `false`; a `tribool` as `true`, `unknown` or `false`; a C string by its text. A value of any other type MUST be converted first.
  - **M12.** The element of a C array or pointer, `a[i]` or `*p`, has the type it is declared with, so `"\(pids[n - 1])"` needs no cast ([ADR-0051](../docs/adr/0051-tobjc-small-fixes.md)).
  - A string that interpolates is a new, owned `TOString`, not an immortal one.

### 5.5 Ternary operators

**F5.**

| Operator | Meaning | Lowered to |
|----------|---------|------------|
| `a <=> b` | −1, 0 or 1 as `a` is less than, equal to or greater than `b`, a `trit` | each operand into a temporary, then `(a > b) - (a < b)` |
| `a &&& b` | Kleene AND of two `tribool`s: their minimum | `__builtin_tmin(a, b)` |
| `a \|\|\| b` | Kleene OR: their maximum | `__builtin_tmax(a, b)` |
| `~~~a` | Kleene NOT: the negation | `-(a)` |

- `<=>` binds tighter than `<` and looser than `<<`. `&&&` binds as `&&`, and `|||` as `||`.
- The operands of `&&&`, `|||` and `~~~` are `tribool`s; a `bool` is converted first.
- `<=>` compares numbers, not objects.
- **M32.** If an operand is a real number, both temporaries have its type, or the wider one of two. With a NaN `<=>` gives 0.

### 5.6 Closures

**M12.** ([ADR-0052](../docs/adr/0052-tobjc-closures.md)) A closure is a function with the values it captured, as an object:

```
int base = 10;
(int) -> int plus = { (x: int) -> int in return x + base; };
int y = plus(5);

lines.sort(by: { (a: Line, b: Line) -> trit in
    return a.number <=> b.number;
});
```

- **The literal** is `{ (a: A, b: B) -> R in … }`. Each parameter has its type. Without `-> R` there is no result. It is written inside a function or a method.
- **`return`** leaves the closure, not the function that holds it.
- **A call** is `f(a, b)`, where `f` has a function type. The arguments have no labels; their number and types are checked. An `f` that may be `nil` MUST be bound with `guard let` first. `r.p(x)` is a message, so a closure in the property `p` is called as `(r.p)(x)`.
- **Captures** are by value. The closure keeps a copy of each local variable and parameter that it names, taken when the literal is evaluated.
  - It MUST NOT assign to a captured variable or take its address.
  - A captured object is retained until the closure is freed. A `weak` or `unowned` variable stays so in the closure.
  - A C array is captured as a pointer to its first element.
- **`self`** is captured if the closure names it or an instance variable. `super` MUST NOT be used.
- **A capture list**, `{ [weak self, weak x] (…) in … }`, captures objects weakly: inside, `x` is a `T?`, which becomes `nil` when the object is freed. With a weak `self`, instance variables MUST be reached through a strong reference: `guard let me = self else { … }`.
- **Types**: a closure may be stored where its own type or `id` is expected. `id` matches any object type in its parameters and result.
- **Errors**: a closure cannot throw yet.
- **M29.** `async { (…) -> R in … }` is a closure that any thread may run (§6.1). Its type is `async (A, B) -> R`. It MAY be stored where the same type without `async` is expected, but not the other way.

## 6. Statements

**F2.** Statements are C's:

- `if`, `while`, `do`, `for`, `switch`;
- `break`, `continue`, `return`, `goto`;
- blocks;
- declarations of local variables, written as in C (`long n = 0;`, `Animal a = Dog();`).

The condition of `if` and `while` MAY be written without parentheses when the statement is a block: `if n > 0 { … }`.

**F5.** `branch` chooses one of three blocks by a `trit` or a `tribool`:

```
branch (a <=> b) {
    case -1: less();
    case 0:  same();
    case 1:  more();
}
branch (ready) {
    case true:    go();
    case unknown: wait();
    case false:   stop();
}
```

- The value MUST be a `trit` or a `tribool`.
- The cases of a `trit` are `-1`, `0` and `1`; those of a `tribool` are `true`, `unknown` and `false`. Each value MUST have exactly one case, in any order.
- Each case ends at the next one. A `break` that would leave a case MUST NOT be written; a `break` inside a loop or a `switch` within a case is allowed.
- `branch` becomes a `switch` on the value, which `tricc` lowers to one comparison and a `B3` ([ADR-0035](../docs/adr/0035-tobjc-ternary-control-and-foundation.md#1-ternary-control-flow)).

**M7.** `defer { … }` runs its block whenever the scope that holds it is left ([ADR-0037](../docs/adr/0037-tobjc-errors-and-defer.md#1-defer)):

```
Note a = Note("a");
defer { printf(c"done\n"); }
```

- The block runs at the end of the scope, and when `return`, `break`, `continue` or a thrown error leaves it.
- The blocks of a scope run last first, interleaved with the releases of its strong locals (§7). A block sees the locals declared before it.
- The block MUST NOT be left: `return`, and `break` or `continue` that would leave it, MUST NOT be written inside it, nor `goto` or a label. A loop inside it may `break` and `continue`.
- A `defer` MUST NOT be written directly in the body of a `switch`, and a function with a `defer` MUST NOT use `goto`.
- An error MUST NOT leave the block: a `try` or `throw` inside it MUST be caught by a `do` inside it. `try?` and `try!` are allowed. Errors caught in the block, or in a `dealloc`, do not change the error that is leaving the scope.

**M7.** Errors are objects of class `TOError` or a subclass (§8), thrown and caught ([ADR-0037](../docs/adr/0037-tobjc-errors-and-defer.md#2-errors-are-toerror-objects)):

```
func look(_ name: TOString) throws -> long {
    if (name.length() == 0) {
        throw TOError(message: "empty name");
    }
    return name.length();
}

do {
    long n = try look(name);
} catch let e as Missing {
    e.report(program: "look");
} catch let e {
    e.message().print();
}
```

- `throws`, after the parameters and before `->`, marks a function, a method or a method of a protocol that may throw. It is part of the method's type: an override, the implementation of a protocol's method, and every class that answers a selector sent to `id`, MUST agree on it; a method without `throws` cannot override one with it. Interfaces carry it.
- An initializer and `main` MUST NOT be declared `throws`.
- `throw e;` throws `e`, which MUST be of class `TOError` or a subclass, and not optional.
- A call of something that may throw MUST be marked with `try`, `try?` or `try!`, and the mark MUST begin one of these statements: `try e;`, a declaration of one variable `T x = try e;`, an assignment `x = try e;`, `return try e;`, or `guard let x = try e else { … }`.
- **M12.** In the last three, the mark MAY instead begin a branch of a conditional that is the whole value: `T x = c ? try f() : y;`, `x = c ? y : try f();`, `return c ? try f() : y;`. Only the branch chosen runs, and a `try` there acts as in the statement it stands for. On the left of such an assignment MUST be a variable or a property ([ADR-0051](../docs/adr/0051-tobjc-small-fixes.md)).
- In the expression after the mark, only the outermost call may throw; its receiver and arguments MUST NOT. A mark whose expression holds no call that may throw is an error. The call runs before anything else in the statement, and the statement's target is written only if it does not throw.
- After `try`, an error leaves the scopes between the call and the innermost `do` that holds it, running their exits, and goes to that `do`'s clauses; outside a `do`, it leaves the function, which MUST be declared `throws`. The function then returns zero.
- `try?` gives `nil` on an error, and drops the error; its call MUST give an object, unless the statement is `try? e;`. `try!` writes `fatal error: ` and the error's description to standard error on an error, and aborts.
- The clauses of `do` are tried in order: `catch let e as C` takes an error of class `C` or a subclass, and binds it as a `C`; `catch let e` takes any error, and `catch` any without a name. A clause after one that takes any error MUST NOT be written. The body of a `do` MUST hold a `try` or `throw` whose error reaches its clauses. An error that no clause takes goes on as from a `try` at the `do`.
- An error with nowhere to go is a compile-time error: a `try` or `throw` outside a `do` that takes it, in a function not declared `throws`.

### 6.1 Tasks and actors

**M29.** ([ADR-0115](../docs/adr/0115-tasks-and-actors.md)) A task computes something in a thread of its own, and ends with the scope that began it:

```
async int low = a.primes();
async TOString page = try load(name);
int n = await low + 1;
TOString text = try await page;
```

- `async T x = e;` starts a task. `T` is the type of `e`, or `void` for a task without a result. `x` is not a variable of type `T`: it MUST be used only after `await`, any number of times, and not in a closure.
- If `e` may throw, `e` MUST begin with `try`, and each `await x` is then a call that may throw (§6).
- When the scope of `x` is left, a task that nobody awaited is cancelled, and in any case waited for. An error that nobody awaited is dropped.
- `TOTask.isCancelled()` is `true` in a task that was cancelled, or that belongs to one that was. A long task SHOULD ask, and return early.
- `await` is a prefix operator, and binds as `!` does. What follows it MUST be the name of a task, or hold a message to an actor.
- `TOTaskGroup<T>` (§8) holds tasks whose number is not known before.

An **actor** is a class whose objects threads may share:

```
actor Account {
    private int money;
    func add(_ n: int) { money += n; }
    func balance() -> int { return money; }
}

await account.add(5);
int now = await account.balance();
```

- One method of an actor runs at a time in each object.
- A message to an actor MUST be in an `await`, unless it is sent to `self` or it is one that every object answers (§8). A message to a value of type `id` or of a protocol needs no `await`, but waits as well.
- While a method awaits a task or another actor, other methods of its actor may run. What it read before SHOULD be read again.
- An actor MUST NOT name a superclass, and no class may inherit from one. It MAY adopt protocols.

A **frozen class** has objects that never change:

```
frozen class Range {
    readonly int from;
    readonly int to;
    init(from: int, to: int) { super.init(); _from = from; _to = to; }
}
```

- Each field MUST be `readonly` or `private`, hold a shareable type, and be set only in initializers.
- A frozen class inherits only from a frozen class or directly from `TOObject`, and a class that inherits from a frozen class MUST be frozen.

A type is **shareable** if two threads may have the same value: numbers, `bool`, `trit` and `tribool`, `Class`, `TOString`, frozen classes such as `TONumber`, `TOFrozenArray<T>` of a shareable `T`, actors, and `async` closures; and `T?` if `T` is. C pointers, structures, `id`, protocols and all other classes are not.

- An `async` closure, and the `e` of an `async` declaration, MUST capture only values of shareable types. They MUST NOT name a variable of the module, unless it is `const` and not a pointer. In a method of an actor they are outside the actor: they send `self` messages with `await`, and MUST NOT name its fields.
- The arguments of a message to an actor from outside, those of its initializers, and the result of the message MUST be of shareable types.
- The result of a task may be of any type.

> **Note.** The compiler checks what a task names, and not what the functions that it calls do. A function that a task calls SHOULD NOT change variables of a module, unless with a lock of `<pthread.h>`.

## 7. Memory

An object is freed when its reference count reaches 0. Classes and string literals are never freed. In phase F2, programs sent `retain` and `release` themselves; from F4 on, the compiler does it (ARC, [ADR-0034](../docs/adr/0034-tobjc-arc.md)).

**F4.** Every value of an object type is **owned**, and must be released once, or **borrowed**:

| Value | Ownership |
|-------|-----------|
| the result of a message or of a TObjC function that returns an object; `C(args)` | owned |
| a variable, a parameter, an instance variable, `self`, a string literal, a class, `nil` | borrowed |
| the result of the `init` family, `super.init(…)` included | borrowed: it is the receiver |

The compiler:

- releases an owned result at the end of the statement, unless it is stored or returned;
- retains a borrowed value stored into a strong variable, property or instance variable, and releases the value that was there;
- releases strong local variables at the end of their scope, and when `return`, `break` or `continue` leaves it;
- returns a borrowed value retained, so that every result is owned;
- releases a class's strong instance variables after the body of its `dealloc`, and gives a `dealloc` to a class that holds objects and declares none.

A program MUST NOT:

- send `retain`, `release`, `autorelease` or `dealloc`;
- send `alloc`: `C(args)` creates objects;
- assign to a parameter of an object type;
- use `goto` in a function with a local variable of an object type;
- declare a variable of an object type directly in the body of a `switch`, outside a block of its own;
- declare a variable with the name of one in an outer scope of the same function that holds an object, or that a `defer` there names ([ADR-0110](../docs/adr/0110-names-that-hide-what-is-released.md)).

**F4.** A property, a field or a local variable may hold its object without counting it:

| Declaration | Type | Counted | When the object is freed |
|-------------|------|---------|--------------------------|
| `weak T? x` | MUST be `T?` | no | `x` becomes `nil` |
| `unowned T x` | `T` or `T?` | no | `x` is left pointing at freed memory |

- Reading a `weak` reference gives the object owned, or `nil`, so it cannot be freed while it is used.
- Reading an `unowned` reference gives it borrowed. Using it after its object is freed is undefined: `unowned` is for references known to outlive their holder.
- A `weak` reference breaks a cycle: a parent that holds its child strongly, and a child that refers to its parent weakly, are both freed when the last outside reference goes.
- Global variables, parameters, pointers and arrays cannot be `weak` or `unowned`.

- **M12.** A `dealloc` may use `self` as any object: it is not freed a second time. A weak reference made to it there is `nil` ([ADR-0053](../docs/adr/0053-faster-tobjc-runtime.md)).
- **M12.** A closure owns the objects it captures. If an object holds a closure that captures it, neither is freed: `[weak self]` breaks the cycle (§5.6).

**M29.** Threads may retain and release the same object at once. That does not make its fields safe: what threads share follows §6.1.

**Later.** `autoreleasepool`.

## 8. The Foundation classes

**F2.** The runtime provides these classes:

| Class | Methods |
|-------|---------|
| `TOObject` | `class func alloc() -> id?`, `init() -> id`, `retain() -> id`, `release()`, `dealloc()`, `class() -> Class`, `respondsTo(_ sel: SEL) -> bool`, `description() -> TOString` |
| `TOString` | `init(cString: const char *)`, `init(octets: const char *, count: int)`, `init(joining: TOString, with: TOString)`, `length() -> int`, `cString() -> const char *`, `print()` |

- `respondsTo(_:)` has the selector `respondsTo:`.
- `init(cString:)` has the selector `initWithCString:`.
- `init(octets:count:)` copies as many octets as it is told, and any of them may be zero. `init(joining:with:)` makes the octets of one string and then those of the other.
- `print` writes the string and a newline to standard output.

**F5.** The module `Foundation`, written in TObjC in [runtime/Foundation.to](runtime/Foundation.to), adds these. Every module except `Foundation` imports it without writing `import`.

| Class or extension | Methods |
|--------------------|---------|
| `TOObject` | `isEqual(_ other: id) -> bool`, by identity; `hash() -> long`, by address |
| `TOString` | `isEqual(_:)` and `hash()`, by the octets; `description()`, the string itself; `appending(_ other: TOString) -> TOString`; `components(separatedBy sep: TOString) -> TOArray<TOString>`; **M6** ([ADR-0036](../docs/adr/0036-tobjc-system-layer.md#5-formatting-in-the-foundation)): `compare(_ other: TOString) -> trit`, by the octets; `hasPrefix(_:) -> bool`; `contains(_:) -> bool`; `octet(at i: int) -> int`, which aborts outside the string; `substring(from:)`; `substring(from:to:)`; `longValue() -> long`, as `atol`; `padded(toWidth width: int) -> TOString`, with spaces before it |
| `TONumber` | `init(long value: long)`; `readonly long longValue`; `compare(_ other: TONumber) -> trit`; `isEqual(_:)`; `hash()`; `description()` |
| `TOArray<Element>` | `count() -> int`; `at(_ i: int) -> Element`, which aborts outside the array; `add(_ x: Element)`; `removeLast()`; `contains(_ x: Element) -> bool`; `joined(separator: TOString) -> TOString`; `description()`, as `[a, b]`; **M6**: `sorted() -> TOArray<Element>`, a copy sorted by the elements' `compare:`; **M12** ([ADR-0052](../docs/adr/0052-tobjc-closures.md)): `sort(by order: (Element, Element) -> trit)`, which sorts the array, and `sorted(by:)`, a copy. Equal elements keep their order; **M13** ([ADR-0054](../docs/adr/0054-tui-kit.md)): `insert(_ x: Element, at i: int)`, `remove(at i: int)` and `index(of x: Element) -> int`, the index of `x` itself or −1 |
| `TODictionary<Key, Value>` | `set(_ value: Value, forKey key: Key)`; `object(forKey key: Key) -> Value?`; `remove(forKey key: Key)`, which does nothing if the key is not there; `count() -> int`; `keys() -> TOArray<Key>` |
| `TOError` | **M7** ([ADR-0037](../docs/adr/0037-tobjc-errors-and-defer.md#2-errors-are-toerror-objects)): `init(message: TOString)`; `message() -> TOString`; `description()`, the message, which subclasses extend; `report(program: TOString)`, which flushes standard output and writes `program: description` and a newline to standard error |
| `TOFrozenArray<Element>` | **M29** ([ADR-0115](../docs/adr/0115-tasks-and-actors.md)): `init(_ from: TOArray<Element>)`, which copies the array; `count() -> int`; `at(_ i: int) -> Element`; `array() -> TOArray<Element>`, a copy; `description()` |
| `TOTask` | **M29**: `class func isCancelled() -> bool` |
| `TOTaskGroup<Element>` | **M29**: `add(_ work: async () -> Element)`, which starts a task; `results() -> TOArray<Element>`, which waits for all, in the order in which they were added; `cancel()`. When the group is freed, tasks whose results nobody asked for are cancelled and waited for |

- Lengths, counts and indices are `int` ([ADR-0053](../docs/adr/0053-faster-tobjc-runtime.md)).
- Arrays and dictionaries are mutable. They retain what they hold and release it when they are freed.
- A dictionary finds keys by `hash` and `isEqual:`, so two strings with the same octets are the same key.

## 9. Compiling a program

`tobjc` compiles a module to Tri-C. A program's module and the **program module** that the driver generates are linked with the shared libraries into a Triune OS executable ([ADR-0031](../docs/adr/0031-tobjc-runtime-abi.md#selectors), [ADR-0083](../docs/adr/0083-shared-libraries.md)).

The `tos` crate builds every `os/user/bin/NAME.to` as the program `/bin/NAME`.

```
tobjc zoo.to -o zoo.c
```
