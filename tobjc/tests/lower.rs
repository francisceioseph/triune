//! Compiles Triune Objective-C modules to C: checks what the C holds, that
//! `tricc` accepts it, and the errors the compiler reports.

const ZOO: &str = "module Zoo;

class Animal {
    TOString name;
    readonly long legs;
    private long serial;

    init(name: TOString, legs: long) {
        super.init();
        self.name = name;
        _legs = legs;
    }

    func speak() -> TOString { return \"...\"; }
    func move(to place: id?, _ fast: bool) {}
    class func kingdom() -> TOString { return \"Animalia\"; }
    func dealloc() { serial = 0; }
}

class Dog : Animal {
    init(name: TOString) { super.init(name: name, legs: 4); }
    func speak() -> TOString { return [super speak]; }
}

func main() -> int {
    Dog rex = Dog(name: \"Rex\");
    rex.move(to: nil, true);
    [rex moveWithTo: nil : false];
    Animal.kingdom().print();
    rex.name = \"Max\";
    long n = rex.legs + rex.name.length();
    return (int)n;
}
";

fn c_of(text: &str) -> tobjc::Output {
    let out = tobjc::compile("t.to", text, &tobjc::no_imports).unwrap_or_else(|e| panic!("{e}"));
    without_lines(out)
}

/// The output with its `#line` directives left out, so that the tests can
/// look for runs of C code.
fn without_lines(mut out: tobjc::Output) -> tobjc::Output {
    let mut c = String::new();
    for l in out
        .c
        .lines()
        .filter(|l| !l.trim_start().starts_with("#line "))
    {
        c.push_str(l);
        c.push('\n');
    }
    out.c = c;
    out
}

fn error_of(text: &str) -> String {
    match tobjc::compile("t.to", text, &tobjc::no_imports) {
        Ok(out) => panic!("compiled:\n{}", out.c),
        Err(e) => e,
    }
}

#[test]
fn a_module_lowers_to_c_that_tricc_compiles() {
    let out = c_of(ZOO);
    let options = tricc::Options {
        include_dirs: vec![tobjc::runtime_dir(), "../os/user/include".into()],
        ..tricc::Options::default()
    };
    if let Err(e) = tricc::compile("zoo.c", &out.c, &options, tricc::Stage::Asm) {
        panic!("{e}\n{}", out.c);
    }
}

#[test]
fn tricc_reports_at_the_tobjc_source() {
    // The C carries `#line`s, so an error that only tricc finds names the
    // line of the module.
    let text = "module M;\ncimport \"stdio.h\";\n\nfunc f() {\n    int x = 1;\n    puts(x);\n}\n";
    let out = tobjc::compile("m.to", text, &tobjc::no_imports).unwrap_or_else(|e| panic!("{e}"));
    let options = tricc::Options {
        include_dirs: vec![tobjc::runtime_dir(), "../os/user/include".into()],
        ..tricc::Options::default()
    };
    let read = |p: &std::path::Path| {
        if p == std::path::Path::new("m.to") {
            Ok(text.to_owned())
        } else {
            std::fs::read_to_string(p)
        }
    };
    let e = tricc::compile_with("m.c", &out.c, &options, tricc::Stage::Asm, &read)
        .unwrap_err()
        .to_string();
    assert!(e.starts_with("m.to:6:"), "{e}");
    assert!(e.ends_with("\n   6 |     puts(x);"), "{e}");
}

#[test]
fn the_c_holds_classes_methods_and_messages() {
    let c = c_of(ZOO).c;
    for part in [
        "struct Zoo_Animal_ivars {\n    id _name;\n    long _legs;\n    long serial;\n};",
        "static id TO_imp_Zoo_Animal_initWithName_legs_(id self, SEL _cmd, id name, long legs)",
        "static void TO_imp_Zoo_Animal_moveWithTo__(id self, SEL _cmd, id place, _Bool fast)",
        "static id TO_imp_Zoo_Animal_name(id self, SEL _cmd) {\n    return to_retain(((struct Zoo_Animal_ivars *)((char *)self + TO_cls_Zoo_Animal.ivar_base))->_name);\n}",
        "static id TO_cimp_Zoo_Animal_kingdom(Class self, SEL _cmd)",
        "(((struct Zoo_Animal_ivars *)((char *)self + TO_cls_Zoo_Animal.ivar_base))->_legs = legs);",
        "(((struct Zoo_Animal_ivars *)((char *)self + TO_cls_Zoo_Animal.ivar_base))->serial = 0);",
        "TO_dealloc_end:",
        "struct TOClass TO_cls_Zoo_Dog = {\n    &TO_meta_Zoo_Dog, -0t1, &TO_cls_Zoo_Animal, \"Dog\",",
        "((void (*)(id, SEL, id, _Bool))to_msgSend)(rex, TO_sel_moveWithTo__, ((id)0), 1);",
        "((void (*)(id, SEL, id))to_msgSend)(rex, TO_sel_setName_, ((id)&TO_str_Zoo_",
        "to_super(&TO_super, (id)self, TO_cls_Zoo_Dog.superclass), TO_sel_speak)",
        "static const struct TOString TO_str_Zoo_0 = {{&TO_cls_Foundation_TOString, -0t1}, 3, \"...\"};",
    ] {
        assert!(c.contains(part), "missing:\n{part}\nin:\n{c}");
    }
}

#[test]
fn both_spellings_name_one_selector() {
    let out = c_of(ZOO);
    let sels: Vec<&str> = out.selectors.iter().map(String::as_str).collect();
    for s in [
        "alloc",
        "init",
        "initWithName:",
        "initWithName:legs:",
        "moveWithTo::",
        "kingdom",
        "setName:",
        "name",
        "legs",
        "length",
        "dealloc",
    ] {
        assert!(sels.contains(&s), "{s} not in {sels:?}");
    }
    assert!(!sels.contains(&"setLegs:"), "legs is readonly");
    assert!(!sels.contains(&"serial"), "serial is private");
}

#[test]
fn errors_name_the_place_and_the_problem() {
    let cases = [
        (
            "module M; class A { } func f() { A a = A(); a.fly(); }",
            "t.to:1:45: error: `A` does not respond to `fly`",
        ),
        (
            "module M; class B : A { }",
            "t.to:1:11: error: unknown superclass `A`: a class must be declared before its subclasses",
        ),
        (
            "module M; class A { func f(x: long) {} } func g() { A a = A(); [a f]; }",
            "does not respond to `f`",
        ),
        (
            "module M; class A { func f(_ x: long) {} } func g() { A a = A(); [a f: 1 : 2]; }",
            "does not respond to `f::`",
        ),
        (
            "module M; class A { func go() -> long { return 0; } } \
             class B { func go() -> id? { return nil; } } func g(x: id) { x.go(); }",
            "classes declare `go` with different types",
        ),
        (
            "module M; class A { long n; } func g() { A a = A(); long k = (a.n = 1); }",
            "a property assignment is a statement",
        ),
        (
            "module M; class A { func dealloc() { super.dealloc(); } }",
            "`dealloc` is sent to `super` by the compiler",
        ),
        (
            "module M; class A { } func g(a: A *) { }",
            "`A` is already a reference",
        ),
        (
            "module M; func g() { printf(c\"x\", n: 1); }",
            "a function call takes no labels",
        ),
        (
            "module M; class A { func f() {} } class B : A { func f() -> long { return 0; } }",
            "`f` overrides a method of another type",
        ),
        (
            "module M; func g(x: id) { [x go]; }",
            "no class declares `go`",
        ),
        (
            "module M; func g() { long x = 1; [x go]; }",
            "is not an object",
        ),
        (
            "module M; func g() { x = ; }",
            "t.to:1:26: error: expected an expression, found `;`",
        ),
    ];
    for (text, want) in cases {
        let e = error_of(text);
        assert!(e.contains(want), "for {text}\nwant: {want}\ngot:  {e}");
    }
}

#[test]
fn init_returns_self_and_dealloc_reaches_super() {
    let c = c_of(
        "module M; class A { init() { if true { return; } } func dealloc() { if true { return; } } }",
    )
    .c;
    assert!(
        c.contains("    {\n        return (id)self;\n    }\n"),
        "{c}"
    );
    assert!(
        c.contains("    {\n        goto TO_dealloc_end;\n    }\n"),
        "{c}"
    );
}

const SHAPES: &str = "module Shapes;
cimport \"stdio.h\";
public long made = 0;
public class Shape {
    public readonly TOString name;
    private long serial;
    long hidden;
    public init(name: TOString) { super.init(); _name = name; }
    public func area() -> long { return 0; }
    public class func unit(_ scale: long, of kind: id?) -> TOString { return \"u\"; }
    func secret() -> long { return serial; }
}
class Internal { }
public extension TOString {
    public func shout() { printf(c\"%s!\\n\", self.cString()); }
}
public func twice(x: long) -> long { return 2 * x; }
";

/// Compiles `text` with the interfaces of the modules of `libs`, each
/// compiled first.
fn with_libs(libs: &[&str], text: &str) -> Result<tobjc::Output, String> {
    let mut map = std::collections::HashMap::new();
    for lib in libs {
        let out = {
            let loader = tobjc::interface::from_map(&map);
            tobjc::compile("lib.to", lib, &loader).unwrap_or_else(|e| panic!("{e}"))
        };
        let name = out.interface[7..out.interface.find(';').unwrap()].to_owned();
        map.insert(name, out.interface);
    }
    let loader = tobjc::interface::from_map(&map);
    tobjc::compile("t.to", text, &loader).map(without_lines)
}

#[test]
fn an_interface_holds_what_is_public() {
    let toi = c_of(SHAPES).interface;
    assert_eq!(
        toi,
        "module Shapes;
cimport \"stdio.h\";

public long made;

public class Shape {
    public readonly TOString name;
    public init(name: TOString);
    public func area() -> long;
    public class func unit(_ scale: long, of kind: id?) -> TOString;
}

public extension TOString {
    public func shout();
}

public func twice(x: long) -> long;
"
    );
    let tokens = tobjc::lex::tokens(&toi).unwrap();
    let again = tobjc::parse::parse_interface(tokens, &["TOObject", "TOString"]).unwrap();
    assert_eq!(
        tobjc::interface::write(&again),
        toi,
        "an interface reads back"
    );
}

#[test]
fn an_imported_class_is_subclassed_and_extended() {
    let out = with_libs(
        &[SHAPES],
        "module Main; import Shapes;
         class Square : Shape {
             private long edge;
             init(side: long) { super.init(name: \"sq\"); edge = side; }
             func area() -> long { return edge * edge; }
         }
         extension Shape { func area() -> long { return 1; } class func zero() -> long { return 0; } }
         func main() -> int {
             Square s = Square(side: 2);
             \"x\".shout();
             return (int)(s.area() + twice(0) + made + Shape.zero() + Shape.unit(1, of: nil).length());
         }",
    )
    .unwrap_or_else(|e| panic!("{e}"));
    for part in [
        "#include <stdio.h>",
        "struct Main_Square_ivars {\n    long edge;\n};",
        "((struct Main_Square_ivars *)((char *)self + TO_cls_Main_Square.ivar_base))->edge",
        "    0, 2, TO_methods_Main_Square, NULL, 0, 0, 0, sizeof(struct Main_Square_ivars), 0,\n",
        "extern long made;",
        "long TO_fn_Shapes_twice(long);",
        "static long TO_imp_Main_Shape_area(id self, SEL _cmd)",
        "struct TOExtension TO_ext_Main_Shape = {&TO_cls_Shapes_Shape, 1, TO_xmethods_Main_Shape, NULL};",
        "struct TOExtension TO_cext_Main_Shape = {&TO_meta_Shapes_Shape, 1, TO_cxmethods_Main_Shape, NULL};",
    ] {
        assert!(out.c.contains(part), "missing:\n{part}\nin:\n{}", out.c);
    }
    assert_eq!(out.imports, ["Shapes"]);
    let symbols: Vec<&str> = out.extensions.iter().map(|e| e.symbol.as_str()).collect();
    assert_eq!(symbols, ["TO_ext_Main_Shape", "TO_cext_Main_Shape"]);
    // The C library's headers are those of Triune OS.
    let libc = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../os/user/include");
    let options = tricc::Options {
        include_dirs: vec![tobjc::runtime_dir(), libc],
        ..tricc::Options::default()
    };
    if let Err(e) = tricc::compile("main.c", &out.c, &options, tricc::Stage::Asm) {
        panic!("{e}\n{}", out.c);
    }
}

#[test]
fn an_extension_of_an_own_class_joins_its_table() {
    let c = c_of("module M; class A { func f() {} } extension A { func g() {} }").c;
    assert!(c.contains("{TO_sel_g, (IMP)TO_imp_M_A_g},"), "{c}");
    assert!(!c.contains("TOExtension"), "{c}");
}

#[test]
fn imports_are_checked() {
    let cases = [
        (
            "module Main; import Shapes; func f() { Shape s = Shape(name: \"a\"); s.secret(); }",
            "`Shape` does not respond to `secret`",
        ),
        (
            "module Main; import Shapes; func f() { Shape s = Shape(name: \"a\"); s.hidden; }",
            "`Shape` does not respond to `hidden`",
        ),
        (
            "module Main; import Shapes { Circle };",
            "t.to:1:14: error: module `Shapes` has no public `Circle`",
        ),
        (
            "module Main; import Shapes { twice }; func f() { Shape s = nil; }",
            "class `Shape` of module `Shapes` is not imported here",
        ),
        ("module Main; import Shapes; class Internal { }", ""),
        (
            "module Main; import Shapes; class Shape { }",
            "class `Shape` is declared twice, in modules `Shapes` and `Main`",
        ),
        (
            "module Main; import Nowhere;",
            "t.to:1:14: error: cannot import `Nowhere`: no interface",
        ),
        (
            "module Main; import Shapes; extension Shape { func area() -> id { return nil; } }",
            "`area` replaces a method of another type",
        ),
        (
            "module Main; extension Nobody { }",
            "unknown class `Nobody`",
        ),
        (
            "module Main; extension TOString { long n; }",
            "an extension adds methods only",
        ),
        (
            "module Main; extension TOString { func dealloc() {} }",
            "an extension cannot declare `dealloc`",
        ),
    ];
    for (text, want) in cases {
        match with_libs(&[SHAPES], text) {
            Ok(out) if want.is_empty() => assert!(out.c.contains("TO_cls_Main_Internal")),
            Ok(out) => panic!("for {text}: compiled\n{}", out.c),
            Err(e) => assert!(
                !want.is_empty() && e.contains(want),
                "for {text}\nwant: {want}\ngot:  {e}"
            ),
        }
    }
}

#[test]
fn modules_cannot_import_each_other() {
    let mut map = std::collections::HashMap::new();
    map.insert("B".to_owned(), "module B;\nimport C;\n".to_owned());
    map.insert("C".to_owned(), "module C;\nimport B;\n".to_owned());
    let e = tobjc::compile(
        "a.to",
        "module A; import B;",
        &tobjc::interface::from_map(&map),
    )
    .unwrap_err();
    assert_eq!(
        e,
        "C.toi:2:1: error: modules import each other: A → B → C → B"
    );
    map.insert("C".to_owned(), "module C;\nimport A;\n".to_owned());
    let e = tobjc::compile(
        "a.to",
        "module A; import B;",
        &tobjc::interface::from_map(&map),
    )
    .unwrap_err();
    assert!(e.contains("A → B → C → A"), "{e}");
}

const NAMED: &str = "module Names;
public protocol Named {
    func title() -> TOString;
    func greet() -> long;
    optional func nickname() -> TOString;
}
extension Named {
    func greet() -> long { return self.title().length(); }
}
public protocol Polite : Named {
    func bow();
}
";

#[test]
fn protocols_are_checked_and_their_defaults_copied() {
    let c = c_of(&format!(
        "{}
         class A : Named {{ func title() -> TOString {{ return \"a\"; }} }}
         class B : TOObject, Named {{
             func title() -> TOString {{ return \"b\"; }}
             func greet() -> long {{ return 0; }}
         }}
         func f(n: Named) -> long {{ [n nickname]; return n.greet() + n.title().length(); }}",
        NAMED.replace("module Names;", "module M;")
    ))
    .c;
    for part in [
        "static long TO_imp_M_A_greet(id self, SEL _cmd)",
        "{TO_sel_greet, (IMP)TO_imp_M_A_greet},",
        "struct TOClass TO_cls_M_B = {\n    &TO_meta_M_B, -0t1, &TO_cls_Foundation_TOObject,",
        "to_release(((id (*)(id, SEL))to_msgSend)(n, TO_sel_nickname));",
    ] {
        assert!(c.contains(part), "missing:\n{part}\nin:\n{c}");
    }
    assert_eq!(
        c.matches("TO_imp_M_B_greet(").count(),
        1,
        "B's own greet only"
    );
}

#[test]
fn an_imported_protocol_brings_its_defaults() {
    let out = with_libs(
        &[NAMED],
        "module Main; import Names;
         class Guest : Polite { func title() -> TOString { return \"g\"; } func bow() {} }
         extension TOString : Named { func title() -> TOString { return self; } }
         func f(g: Guest) -> long { return g.greet() + \"x\".greet(); }",
    )
    .unwrap_or_else(|e| panic!("{e}"));
    for part in [
        "static long TO_imp_Main_Guest_greet(id self, SEL _cmd)",
        "static long TO_imp_Main_TOString_greet(id self, SEL _cmd)",
        "struct TOExtension TO_ext_Main_TOString = {&TO_cls_Foundation_TOString, 2,",
    ] {
        assert!(out.c.contains(part), "missing:\n{part}\nin:\n{}", out.c);
    }
    let toi = c_of(NAMED).interface;
    assert!(
        toi.contains("public extension Named {\n    func greet() -> long { return self . title ( ) . length ( ) ; }\n}"),
        "{toi}"
    );
}

#[test]
fn protocol_errors() {
    let cases = [
        (
            "module Main; import Names; class A : Named { }",
            "t.to:1:28: error: `A` does not implement `title` of `Named`",
        ),
        (
            "module Main; import Names; class A : Polite { func title() -> TOString { return \"\"; } }",
            "`A` does not implement `bow` of `Polite`",
        ),
        (
            "module Main; import Names; class A : Named { func title() -> long { return 0; } }",
            "`A` implements `title` of `Named` with another type",
        ),
        (
            "module Main; import Names; func f(n: Named) { n.nickname(); }",
            "`nickname` is optional in `Named`: send it in brackets",
        ),
        (
            "module Main; import Names; func f(n: Named) { n.fly(); }",
            "`Named` does not respond to `fly`",
        ),
        (
            "module Main; class A : TOObject, Other { }",
            "unknown protocol `Other`",
        ),
        (
            "module Main; protocol P { class func make() -> id; }",
            "a protocol declares instance methods only",
        ),
        (
            "module Main; protocol P { func f() { } }",
            "expected `;`, found `{`",
        ),
        (
            "module Main; import Names; extension Named { func extra() { } }",
            "the default methods of `Named` belong in its module, `Names`",
        ),
        (
            "module Main; import Names { Polite }; func f(n: Named) { }",
            "protocol `Named` of module `Names` is not imported here",
        ),
    ];
    for (text, want) in cases {
        match with_libs(&[NAMED], text) {
            Ok(out) => panic!("for {text}: compiled\n{}", out.c),
            Err(e) => assert!(e.contains(want), "for {text}\nwant: {want}\ngot:  {e}"),
        }
    }
}

#[test]
fn nil_is_checked() {
    let c = c_of(
        "module M;
         class A {
             TOString? nick;
             func name() -> TOString { return \"a\"; }
             func take(s: TOString) {}
         }
         class B : A { }
         func pick(a: A?) -> A? { return a; }
         func f(a: A?, b: B) -> long {
             A x = a ?? b;
             A y = b;
             TOString? n = a?.name();
             long k = a?.name()?.length();
             guard let z = pick(a) else { return 0; }
             z.take(s: z.name());
             return x.name().length() + k;
         }",
    )
    .c;
    for part in [
        "    id TO_tmp_0 = 0;\n",
        "id x = to_retain(((TO_tmp_0 = a) ? TO_tmp_0 : (id)(b)));",
        "id n = ((id (*)(id, SEL))to_msgSend)(a, TO_sel_name);",
        "    id z = TO_fn_M_pick(a);\n    if (!z)\n    {\n        {\n            TO_ret = 0;\n            to_release(z);",
        "to_created(((id (*)(id, SEL))to_msgSend)(((id (*)(id, SEL))to_msgSend)((id)&TO_cls_M_A, TO_sel_alloc), TO_sel_init), &TO_cls_M_A)",
    ] {
        if part.starts_with("to_created") {
            let c2 = c_of("module M; class A { } func f() { A a = A(); }").c;
            assert!(c2.contains(part), "missing:\n{part}\nin:\n{c2}");
            continue;
        }
        assert!(c.contains(part), "missing:\n{part}\nin:\n{c}");
    }
}

#[test]
fn nil_errors() {
    let head = "module M;
         protocol P { func p(); }
         class A { func name() -> TOString { return \"a\"; } func take(s: TOString) {} }
         class B : A { }
         class C : P { func p() {} }";
    let cases = [
        (
            "func f() { TOString s = nil; }",
            "a value of type `id?` may be nil, but `TOString` cannot hold nil",
        ),
        (
            "func f(x: TOString?) { A a = A(); a.take(s: x); }",
            "a value of type `TOString?` may be nil",
        ),
        (
            "func f() { TOString s; }",
            "`s` cannot hold nil, so it needs a value; or declare it `TOString?`",
        ),
        (
            "A? a = A();",
            "a global object starts as `nil` or a string literal: set `a` in a function",
        ),
        (
            "func f(a: A?) { a.name(); }",
            "this `A?` may be nil: send `name` with `?.`, or bind it with `guard let`",
        ),
        (
            "func f(a: A?) { [a takeWithS: \"s\"]; }",
            "this `A?` may be nil: send `takeWithS:` with `?.`",
        ),
        (
            "func f(a: A?) -> TOString { return a?.name(); }",
            "a value of type `TOString?` may be nil",
        ),
        (
            "func f(a: A) { B b = a; }",
            "a value of type `A` is given where a `B` is expected",
        ),
        (
            "func f(a: A) { P p = a; }",
            "a value of type `A` is given where a `P` is expected",
        ),
        (
            "func f(c: C) { P p = c; A? a = nil; a = c; }",
            "a value of type `C` is given where a `A?` is expected",
        ),
        (
            "func f(a: A?) { guard let b = a else { } }",
            "the `else` of `guard` must leave the scope",
        ),
        (
            "func f() { long? n = 0; }",
            "only an object type may be optional",
        ),
        (
            "func g(a: A) {} func f(a: A?) { g(a); }",
            "a value of type `A?` may be nil",
        ),
        (
            "A? global = nil; long n = 1; TOString t = nil;",
            "may be nil",
        ),
        (
            "id x = nil ?? nil;",
            "`??` is used inside functions and methods only",
        ),
    ];
    for (text, want) in cases {
        let e = error_of(&format!("{head}\n{text}"));
        assert!(e.contains(want), "for {text}\nwant: {want}\ngot:  {e}");
    }
}

#[test]
fn selectors_are_values() {
    let out = c_of(
        "module M; protocol P { optional func nick() -> TOString; }
         func f(p: P) -> SEL {
             if p.respondsTo(#selector(nick)) { [p nick]; }
             SEL a = #selector(resize(width:height:));
             SEL b = #selector(add(_:));
             return #selector(init(name:legs:));
         }",
    );
    for part in [
        "((_Bool (*)(id, SEL, SEL))to_msgSend)(p, TO_sel_respondsTo_, TO_sel_nick)",
        "SEL a = TO_sel_resizeWithWidth_height_;",
        "SEL b = TO_sel_add_;",
        "return TO_sel_initWithName_legs_;",
    ] {
        assert!(out.c.contains(part), "missing:\n{part}\nin:\n{}", out.c);
    }
    assert!(out.selectors.contains("resizeWithWidth:height:"));
}

const ARC: &str = "module M;
class A {
    TOString? nick;
    func name() -> TOString { return \"a\"; }
    func me() -> A { return self; }
}
class B : A {
    func dealloc() { if true { return; } }
}
func make() -> A { return A(); }
func f(a: A) -> long {
    A x = a;
    a.me().name();
    make();
    x = make();
    for (long i = 0; i < 3; i++) {
        A w = A();
        if (w.name().length() > 2) { continue; }
        while (true) { A v = A(); break; }
    }
    for (A y = make(); false; ) { }
    return x.name().length();
}
";

#[test]
fn arc_retains_releases_and_stores() {
    let out = c_of(ARC);
    let c = &out.c;
    for part in [
        // Getters return owned values; setters keep their own reference.
        "    return to_retain(((struct M_A_ivars *)((char *)self + TO_cls_M_A.ivar_base))->_nick);",
        "    to_store(&((struct M_A_ivars *)((char *)self + TO_cls_M_A.ivar_base))->_nick, to_retain(value));",
        // A borrowed result is retained, an owned one is not.
        "    return to_retain(((id)self));",
        "    return to_created(",
        // A class that holds objects releases them in a synthesized dealloc,
        // and a written dealloc releases them after its body.
        "static void TO_imp_M_A_dealloc(id self, SEL _cmd) {\n    struct TOSuper TO_super;\n    to_clear(&((struct M_A_ivars *)((char *)self + TO_cls_M_A.ivar_base))->_nick);\n",
        // Locals.
        "    id x = to_retain(a);\n",
        "    to_release(((id (*)(id, SEL))to_msgSend)((TO_tmp_0 = ((id (*)(id, SEL))to_msgSend)(a, TO_sel_me)), TO_sel_name));\n    to_release(TO_tmp_0), TO_tmp_0 = 0;\n",
        "    to_release(TO_fn_M_make());\n",
        "    (x = to_swap(TO_fn_M_make(), x));\n",
        // Conditions release their temporaries once evaluated.
        ", to_release(TO_tmp_1), TO_tmp_1 = 0, TO_cond))\n",
        // continue and break release the locals of the scopes they leave.
        "            to_release(w);\n            continue;\n",
        "            to_release(v);\n            break;\n",
        "        to_release(w);\n    }\n",
        // A for that declares an object holds it in a block of its own.
        "    {\n        id y = TO_fn_M_make();\n        for (; 0; )\n",
        // return releases every local, after computing its value.
        "        to_release(x);\n        return TO_ret;\n",
    ] {
        assert!(c.contains(part), "missing:\n{part}\nin:\n{c}");
    }
    assert!(
        !c.contains(
            "TO_imp_M_B_dealloc(id self, SEL _cmd) {\n    struct TOSuper TO_super;\n    to_clear"
        ),
        "B holds nothing of its own"
    );
    let options = tricc::Options {
        include_dirs: vec![tobjc::runtime_dir(), "../os/user/include".into()],
        ..tricc::Options::default()
    };
    if let Err(e) = tricc::compile("arc.c", c, &options, tricc::Stage::Asm) {
        panic!("{e}\n{c}");
    }
}

#[test]
fn arc_errors() {
    for (text, want) in [
        (
            "module M; func f(a: id) { a.release(); }",
            "`release` is sent by the compiler",
        ),
        (
            "module M; func f(a: id) { [a retain]; }",
            "`retain` is sent by the compiler",
        ),
        (
            "module M; class A { } func f() { id a = [A alloc]; }",
            "`alloc` is sent by `C(…)`",
        ),
        ("module M; func f(a: id) { a = a; }", "`a` is a parameter"),
        // An object that the inner `return` could not release (ADR-0110).
        (
            "module M; class A { } func f() { A a = A(); { A a = A(); return; } }",
            "`a` would hide a variable that is still needed",
        ),
        (
            "module M; class A { } func f() { A a = A(); { int a = 1; } }",
            "`a` would hide a variable that is still needed",
        ),
        (
            "module M; class A { } func f(b: A?) { guard let a = b else { return; } { guard let a = b else { return; } } }",
            "`a` would hide a variable that is still needed",
        ),
        (
            "module M; func g(n: int) { } func f() { int n = 1; defer { g(n); } { int n = 2; } }",
            "`n` would hide a variable that is still needed",
        ),
        (
            "module M; func f(a: id) { id b = a; goto out; out: return; }",
            "`goto` cannot be used",
        ),
        (
            "module M; func f(a: id, k: long) { switch (k) { case 1: id b = a; break; } }",
            "declare it in a block of its own",
        ),
    ] {
        let e = error_of(text);
        assert!(e.contains(want), "{text}\ngave: {e}");
    }
    // A parameter of a C type may be assigned, and goto is fine without
    // objects.
    c_of("module M; func f(k: long) { k = 1; goto out; out: return; }");
}

const DEFER: &str = "
module M;
cimport \"stdio.h\";
func make() -> id { return TOObject(); }
func f(n: long) -> long {
    id a = make();
    defer { printf(c\"one\\n\"); }
    id b = make();
    defer {
        printf(c\"two\\n\");
        id c = make();
    }
    for (long i = 0; i < n; i++) {
        defer { printf(c\"step\\n\"); }
        if (i == 2) {
            break;
        }
    }
    if (n > 5) {
        return n;
    }
    return 0;
}
";

#[test]
fn defer_runs_at_every_exit() {
    let out = c_of(DEFER);
    let c = &out.c;
    for part in [
        // break runs the body's defer before it leaves.
        "            {\n                printf(\"step\\n\");\n            }\n            break;\n",
        // The end of the loop's body runs it too.
        "        {\n            printf(\"step\\n\");\n        }\n    }\n",
        // return runs the defers and releases, last first, after computing
        // its value; a defer's own locals are released inside it.
        "            TO_ret = n;\n            {\n                printf(\"two\\n\");\n                id c = TO_fn_M_make();\n                to_release(c);\n            }\n            to_release(b);\n            {\n                printf(\"one\\n\");\n            }\n            to_release(a);\n            return TO_ret;\n",
    ] {
        assert!(c.contains(part), "missing:\n{part}\nin:\n{c}");
    }
    let options = tricc::Options {
        include_dirs: vec![tobjc::runtime_dir(), "../os/user/include".into()],
        ..tricc::Options::default()
    };
    if let Err(e) = tricc::compile("defer.c", c, &options, tricc::Stage::Asm) {
        panic!("{e}\n{c}");
    }
}

#[test]
fn defer_errors() {
    for (text, want) in [
        (
            "module M; func f() { defer { return; } }",
            "`return` cannot leave the body of `defer`",
        ),
        (
            "module M; func f() { while (1) { defer { break; } } }",
            "`break` cannot leave the body of `defer`",
        ),
        (
            "module M; func f() { while (1) { defer { continue; } } }",
            "`continue` cannot leave the body of `defer`",
        ),
        (
            "module M; func f() { defer { goto out; } out: return; }",
            "cannot use `goto`",
        ),
        (
            "module M; func f() { defer { } goto out; out: return; }",
            "`goto` cannot be used",
        ),
        (
            "module M; func f(k: long) { switch (k) { case 1: defer { } break; } }",
            "a `case` could jump past this `defer`",
        ),
    ] {
        let e = error_of(text);
        assert!(e.contains(want), "{text}\ngave: {e}");
    }
    // A loop inside the body may break and continue by itself.
    c_of("module M; func f() { defer { while (1) { break; } } }");
}

const ERRORS: &str = "
module M;
cimport \"stdio.h\";
class Missing : TOError {
    init() { super.init(message: \"missing\"); }
}
func find(n: long) throws -> TOString {
    if (n < 0) {
        throw Missing();
    }
    return \"found\";
}
func count(n: long) throws -> long {
    id a = TOObject();
    defer { printf(c\"left\\n\"); }
    TOString s = try find(n);
    return s.length();
}
func twice(n: long) throws {
    long k = try count(n);
    k = try count(k);
    try count(n);
}
func main() -> int {
    do {
        TOString s = try find(-1);
        s.print();
    } catch let e as Missing {
        e.message().print();
    } catch let e {
        e.report(program: \"m\");
    }
    TOString? maybe = try? find(1);
    TOString sure = try! find(1);
    return 0;
}
";

#[test]
fn errors_travel_in_a_slot() {
    let out = c_of(ERRORS);
    let c = &out.c;
    for part in [
        // throw fills the slot, and the function returns zero.
        "        to_throw(to_created(",
        "&TO_cls_M_Missing));\n        return 0;\n",
        // A try keeps the result until the slot is tested; an error leaves
        // through the defers and releases, outside the slot, and the variable is declared
        // after the test.
        "    TO_tmp_0 = TO_fn_M_find(n);\n    if (to_error)\n    {\n        {\n            id TO_thrown = to_caught();\n            {\n                printf(\"left\\n\");\n            }\n            to_release(a);\n            to_throw(TO_thrown);\n        }\n        return 0;\n    }\n    id s = TO_tmp_0;\n",
        // Scalars wait in values of their own type; a void function returns.
        "    long TO_val_0;\n",
        "    TO_val_1 = TO_fn_M_count(k);\n    if (to_error)\n    {\n        return;\n    }\n    (k = TO_val_1);\n",
        // In a do, an error goes to the catch clauses, tried in order.
        "            goto TO_catch_0;\n",
        "    goto TO_done_0;\nTO_catch_0:\n    {\n        id TO_err = to_caught();\n        if (to_is_kind(TO_err, &TO_cls_M_Missing))\n        {\n            id e = TO_err;\n",
        "            to_release(e);\n        }\n        else\n        {\n            id e = TO_err;\n",
        // try? drops the error, try! ends the program.
        "    if (to_error)\n        to_release(to_caught());\n    id maybe = TO_tmp_2;\n",
        "    if (to_error)\n        to_fatal_error();\n",
    ] {
        assert!(c.contains(part), "missing:\n{part}\nin:\n{c}");
    }
    let options = tricc::Options {
        include_dirs: vec![tobjc::runtime_dir(), "../os/user/include".into()],
        ..tricc::Options::default()
    };
    if let Err(e) = tricc::compile("errors.c", c, &options, tricc::Stage::Asm) {
        panic!("{e}\n{c}");
    }
}

#[test]
fn an_error_not_caught_goes_on() {
    let c = c_of(
        "module M;
         class Late : TOError { init() { super.init(message: \"late\"); } }
         func f() throws { throw Late(); }
         func g() throws {
             do { try f(); } catch let e as Late { e.message().print(); }
         }",
    )
    .c;
    let part =
        "        else\n        {\n            to_throw(TO_err);\n            return;\n        }\n";
    assert!(c.contains(part), "missing:\n{part}\nin:\n{c}");
}

#[test]
fn throws_is_part_of_the_interface() {
    let lib = "module Lib;
               public func risky() throws -> long { return 1; }
               public class Box {
                   public init() { super.init(); }
                   public func open() throws {}
               }
               public protocol Opener { func open() throws; }";
    let toi = c_of(lib).interface;
    for part in [
        "public func risky() throws -> long;",
        "    public func open() throws;",
        "    func open() throws;",
    ] {
        assert!(toi.contains(part), "missing {part} in:\n{toi}");
    }
    let e = with_libs(
        &[lib],
        "module Main; import Lib; func f() -> long { return risky(); }",
    )
    .unwrap_err();
    assert!(e.contains("`risky` may throw"), "{e}");
    let e = with_libs(
        &[lib],
        "module Main; import Lib; func f() { Box b = Box(); b.open(); }",
    )
    .unwrap_err();
    assert!(e.contains("`open` may throw"), "{e}");
    with_libs(
        &[lib],
        "module Main; import Lib; func f() throws -> long { Box b = Box(); try b.open(); return try risky(); }",
    )
    .unwrap_or_else(|e| panic!("{e}"));
}

#[test]
fn error_errors() {
    let head = "module M; class Bad : TOError { init() { super.init(message: \"bad\"); } }
                func f() throws -> long { return 1; }
                func o() throws -> TOString { return \"o\"; } ";
    for (body, want) in [
        (
            "func g() -> long { return f(); }",
            "`f` may throw: mark the call with `try`",
        ),
        (
            "func g() throws -> long { return 1 + try f(); }",
            "`try` must begin a statement",
        ),
        (
            "func g() throws { long a = 1, b = try f(); }",
            "`try` must begin a statement",
        ),
        ("func g() { try f(); }", "this error is not caught"),
        ("func g() { throw Bad(); }", "this error is not caught"),
        (
            "func g() throws { throw TOObject(); }",
            "`throw` takes a `TOError`",
        ),
        (
            "func g() throws { TOError? e = nil; throw e; }",
            "may be nil",
        ),
        (
            "func g() throws -> long { return try 1; }",
            "nothing in this `try` throws",
        ),
        (
            "func g() throws -> long { return try o().length(); }",
            "only the outermost call",
        ),
        (
            "func g() throws { TOString s = try o().appending(try o()); }",
            "must begin a statement",
        ),
        (
            "func g() throws { defer { try f(); } }",
            "an error cannot leave the body of `defer`",
        ),
        (
            "func g() { do { try f(); } catch let e as Bad { } }",
            "this error is not caught",
        ),
        (
            "func g() { do { try f(); } catch { } catch let e { } }",
            "never reached",
        ),
        (
            "func g() { do { try f(); } catch let e as TOString { } }",
            "is not an error",
        ),
        (
            "func g() { do { long n = 1; } catch { } }",
            "nothing in the body of this `do` throws",
        ),
        (
            "func g() { do { do { try f(); } catch { } } catch { } }",
            "nothing in the body of this `do` throws",
        ),
        (
            "func g() { long n = try? f(); }",
            "`try?` gives nil on an error",
        ),
        (
            "func main() throws -> int { return 0; }",
            "`main` cannot throw yet",
        ),
        (
            "class C { init() throws { super.init(); } }",
            "an initializer cannot throw yet",
        ),
        (
            "class A { init() { super.init(); } func run() throws {} }
             class B : A { func run() {} }",
            "`run` overrides a method of another type",
        ),
        (
            "protocol P { func run() throws; }
             class C : P { init() { super.init(); } func run() {} }",
            "implements `run` of `P` with another type",
        ),
        (
            "class A { init() { super.init(); } func run() throws {} }
             class B { init() { super.init(); } func run() {} }
             func g(x: id) { x.run(); }",
            "classes declare `run` with different types",
        ),
    ] {
        let text = format!("{head}{body}");
        let e = error_of(&text);
        assert!(e.contains(want), "{body}\ngave: {e}");
    }
    // A defer may hold a whole do/catch, and try? and try!.
    c_of(&format!(
        "{head}func g() {{ defer {{ do {{ try f(); }} catch {{ }} TOString? s = try? o(); TOString t = try! o(); }} }}"
    ));
}

/// Real numbers are C's, with their descriptions (ADR-0095).
#[test]
fn real_numbers() {
    let c = c_of(
        "module M;
         func f(x: double, y: float) -> TOString {
             double z = x * 1.5e-3 + 0.25 + 0x1.8p-1 + 1. / 3;
             return \"\\(z) \\(y)\";
         }",
    )
    .c;
    for part in [
        "1.5e-3",
        "0x1.8p-1",
        "to_string_of_double(z)",
        "to_string_of_float(y)",
    ] {
        assert!(c.contains(part), "missing:\n{part}\nin:\n{c}");
    }
    let e = error_of("module M; func f() { id x = #1.5; }");
    assert!(e.contains("a `TONumber` holds an integer"), "{e}");
}

/// The ternary reals of Tri-C, in every place a type has (ADR-0104).
#[test]
fn ternary_real_numbers() {
    let c = c_of(
        "module M;
         class Body {
             __tdouble mass;
             func scaled(by: __tfloat) -> __tdouble { return self.mass * by; }
         }
         func f(b: Body?, x: __tfloat, d: double) -> TOString {
             __tdouble z = b?.scaled(by: x) + 0t1.T + 0t1p-3;
             trit t = 1 <=> z;
             trit u = x <=> 0.1tf;
             trit v = 1 <=> d;
             TOString s = \"\\(1 / d) \\(2 * 0.5) \\(3 - x) \\(-0.1t)\";
             return \"\\(z) \\(x)\";
         }",
    )
    .c;
    for part in [
        "(__tdouble (*)(id, SEL, __tfloat))to_msgSendReal)",
        "0t1.T",
        "0t1p-3",
        "__tdouble TO_l_0, TO_r_0;",
        "__tfloat TO_l_1, TO_r_1;",
        "double TO_l_2, TO_r_2;",
        "to_string_of_tdouble(z)",
        "to_string_of_tfloat(x)",
        "to_string_of_double((1 / d))",
        "to_string_of_double((2 * 0.5))",
        "to_string_of_tfloat((3 - x))",
        "to_string_of_tdouble(-(0.1t))",
    ] {
        assert!(c.contains(part), "missing:\n{part}\nin:\n{c}");
    }
    for number in ["1.5t", "0t1p-3"] {
        let e = error_of(&format!("module M; func f() {{ id x = #{number}; }}"));
        assert!(e.contains("a `TONumber` holds an integer"), "{e}");
    }
}

#[test]
fn strings_interpolate_values() {
    let c = c_of(
        "module M;
         func f(n: long, s: TOString) -> TOString { return \"n = \\(n), s = \\(s)!\"; }",
    )
    .c;
    for part in [
        "to_interpolate(5, ((id)&TO_str_M_0), (TO_tmp_0 = to_string_of_long((long)(n))), ((id)&TO_str_M_1), (TO_tmp_1 = ((id (*)(id, SEL))to_msgSend)(s, TO_sel_description)), ((id)&TO_str_M_2))",
        "4, \"n = \"}",
        "6, \", s = \"}",
    ] {
        assert!(c.contains(part), "missing:\n{part}\nin:\n{c}");
    }
    // A literal takes the type of the other side.
    let c = c_of("module M; func f(n: long) { \"\\(8 * n)\".print(); }").c;
    assert!(c.contains("to_string_of_long((long)((8 * n)))"), "{c}");
    for (text, want) in [
        (
            "module M; func f(p: void *) { \"\\(p)\".print(); }",
            "a string describes an object, a number, a `bool`, a `tribool` or a C string, not a `void *`",
        ),
        ("module M; func f() { \"\\(1 +)\".print(); }", "expected"),
        (
            "module M; func f() { \"\\(1 2)\".print(); }",
            "expected `)`",
        ),
        ("module M; func f() { \"\\(1\"; }", "unterminated"),
    ] {
        let e = error_of(text);
        assert!(e.contains(want), "{text}\ngave: {e}");
    }
}

#[test]
fn parentheses_may_start_with_a_message_to_a_class() {
    c_of(
        "module M; class A { init() { super.init(); } class func n() -> long { return 1; } }
          func f() -> long { if (A.n() == 1 && (A().hash() != 0)) { return (A.n()); } return 0; }",
    );
}

#[test]
fn weak_and_unowned_references() {
    let out = c_of(
        "module M;
         class Node {
             weak Node? parent;
             unowned Node? root;
             private weak Node? sibling;
             func link(n: Node) -> long {
                 sibling = n;
                 weak Node? w = n;
                 unowned Node u = n;
                 w = nil;
                 return sibling?.parent == nil;
             }
         }",
    );
    let c = &out.c;
    let path =
        |f: &str| format!("((struct M_Node_ivars *)((char *)self + TO_cls_M_Node.ivar_base))->{f}");
    for part in [
        format!("    return to_weak_load(&{});", path("_parent")),
        format!("    to_weak_store(&{}, value);", path("_parent")),
        format!("    return to_retain({});", path("_root")),
        format!("    {} = value;", path("_root")),
        format!("    to_weak_store(&{}, n);", path("sibling")),
        "    id w = 0;\n    to_weak_store(&w, n);\n".to_owned(),
        "    id u = n;\n".to_owned(),
        "    to_weak_store(&w, ((id)0));\n".to_owned(),
        format!("((TO_tmp_0 = to_weak_load(&{}))", path("sibling")),
        // dealloc unregisters weak instance variables, and leaves unowned
        // ones alone.
        format!(
            "    to_weak_store(&{}, 0);\n    to_weak_store(&{}, 0);\n    ((void",
            path("_parent"),
            path("sibling")
        ),
        "        to_weak_store(&w, 0);\n        return TO_ret;\n".to_owned(),
    ] {
        assert!(c.contains(&part), "missing:\n{part}\nin:\n{c}");
    }
    assert!(!c.contains(&format!("to_clear(&{})", path("_root"))), "{c}");
    let toi = c_of("module M; public class A { public weak A? up; }").interface;
    assert!(toi.contains("    public weak A? up;"), "{toi}");
    let options = tricc::Options {
        include_dirs: vec![tobjc::runtime_dir(), "../os/user/include".into()],
        ..tricc::Options::default()
    };
    if let Err(e) = tricc::compile("weak.c", c, &options, tricc::Stage::Asm) {
        panic!("{e}\n{c}");
    }

    for (text, want) in [
        ("module M; class A { weak A parent; }", "declare it `A?`"),
        (
            "module M; func f(a: id) { weak id w = a; }",
            "declare it `id?`",
        ),
        (
            "module M; class A { weak long n; }",
            "so it holds an object",
        ),
        (
            "module M; weak id? g;",
            "only local variables and properties",
        ),
    ] {
        let e = error_of(text);
        assert!(e.contains(want), "{text}\ngave: {e}");
    }
}

const TERNARY: &str = "module M;
cimport \"stdio.h\";
func f(a: long, b: long, ready: tribool, done: bool) -> trit {
    tribool t = done;
    tribool u = true;
    t = done &&& unknown;
    tribool v = ~~~(ready ||| false);
    branch (a <=> b) {
    case -1:
        printf(c\"less\\n\");
    case 0:
        printf(c\"same\\n\");
    case 1:
        for (long i = 0; i < 2; i++) { break; }
    }
    branch v {
    case true: return 1;
    case unknown: return 0;
    case false: return -1;
    }
    return a <=> b;
}
";

#[test]
fn ternary_control_flow() {
    let c = c_of(TERNARY).c;
    for part in [
        "__trit TO_fn_M_f(long a, long b, __trit ready, _Bool done) {\n    long TO_l_0, TO_r_0;\n",
        "    __trit t = ((__trit)((done) ? 1 : -1));\n",
        "    __trit u = 1;\n",
        "(t = __builtin_tmin(((__trit)((done) ? 1 : -1)), 0));",
        "__trit v = ((__trit)-((__builtin_tmax(ready, -1))));",
        "switch ((long)((((__trit)((TO_l_0 = a), (TO_r_0 = b), (TO_l_0 > TO_r_0) - (TO_l_0 < TO_r_0))))))\n    {\n    case -1:\n        {\n",
        "        }\n        break;\n    case 0:\n",
        "    switch ((long)(v))\n    {\n    case 1:\n",
    ] {
        assert!(c.contains(part), "missing:\n{part}\nin:\n{c}");
    }
    let options = tricc::Options {
        include_dirs: vec![tobjc::runtime_dir(), "../os/user/include".into()],
        ..tricc::Options::default()
    };
    if let Err(e) = tricc::compile("ternary.c", &c, &options, tricc::Stage::Asm) {
        panic!("{e}\n{c}");
    }
}

#[test]
fn ternary_errors() {
    for (text, want) in [
        (
            "module M; func f(t: trit) { branch t { case -1: ; case 1: ; } }",
            "0 is missing",
        ),
        (
            "module M; func f(t: trit) { branch t { case 1: ; case 1: ; case 0: ; } }",
            "case 1 is repeated",
        ),
        (
            "module M; func f(t: tribool) { branch t { case 1: ; case 0: ; case -1: ; } }",
            "a case of a `tribool` is false, unknown or true",
        ),
        (
            "module M; func f(n: long) { branch n { case -1: ; case 0: ; case 1: ; } }",
            "not a `long`",
        ),
        (
            "module M; func f(t: trit) { branch t { case -1: break; case 0: ; case 1: ; } }",
            "remove its `break`",
        ),
        (
            "module M; func f(n: long) -> tribool { return n &&& true; }",
            "not a `long`",
        ),
        (
            "module M; func f(t: trit) { tribool b = t; }",
            "convert it with a cast",
        ),
        (
            "module M; func f(a: id) -> trit { return a <=> a; }",
            "not objects",
        ),
    ] {
        let e = error_of(text);
        assert!(e.contains(want), "{text}\ngave: {e}");
    }
    // A loop inside a case may break.
    c_of(
        "module M; func f(t: trit) { branch t { case -1: while (true) { break; } case 0: ; case 1: ; } }",
    );
}

#[test]
fn the_foundation_is_written_in_tobjc() {
    let f = tobjc::foundation();
    for part in [
        "public frozen class TONumber {\n    public readonly long longValue;\n    public init(long value: long);",
        "public class TOArray<Element> {",
        "    public func at(_ i: int) -> Element;",
        "public class TODictionary<Key, Value> {",
        "    public func set(_ value: Value, forKey key: Key);",
        "    public func components(separatedBy sep: TOString) -> TOArray<TOString>;",
        "public extension TOString {",
    ] {
        assert!(
            f.interface.contains(part),
            "missing:\n{part}\nin:\n{}",
            f.interface
        );
    }
    assert!(
        f.extensions
            .iter()
            .any(|e| e.symbol == "TO_ext_Foundation_TOString")
    );
    let options = tricc::Options {
        include_dirs: vec![tobjc::runtime_dir(), "../os/user/include".into()],
        ..tricc::Options::default()
    };
    if let Err(e) = tricc::compile("Foundation.c", &f.c, &options, tricc::Stage::Asm) {
        panic!("{e}\n{}", f.c);
    }
}

#[test]
fn literals_make_numbers_and_collections() {
    let c = c_of(
        "module M;
         func f(a: TOString) -> long {
             TOArray xs = [a, #42, #(1 + 2)];
             TODictionary d = [\"k\": a, a: #0];
             TOArray none = [];
             TODictionary empty = [:];
             [xs add: a];
             return xs.count() + d.count() + none.count() + empty.count();
         }",
    )
    .c;
    for part in [
        "id xs = to_array_literal(3, a, (TO_tmp_0 = to_created(((id (*)(id, SEL, long))to_msgSend)(((id (*)(id, SEL))to_msgSend)((id)&TO_cls_Foundation_TONumber, TO_sel_alloc), TO_sel_initWithLong_, 42), &TO_cls_Foundation_TONumber)), ",
        "id d = to_dictionary_literal(2, ((id)&TO_str_M_0), a, a, ",
        "id none = to_array_literal(0);",
        "id empty = to_dictionary_literal(0);",
        "((void (*)(id, SEL, id))to_msgSend)(xs, TO_sel_add_, a);",
    ] {
        assert!(c.contains(part), "missing:\n{part}\nin:\n{c}");
    }
    for (text, want) in [
        (
            "module M; func f() { TOArray a = [1, 2]; }",
            "box a number with `#`",
        ),
        (
            "module M; func f(x: id?) { TOArray a = [x]; }",
            "may be nil",
        ),
    ] {
        let e = error_of(text);
        assert!(e.contains(want), "{text}\ngave: {e}");
    }
}

#[test]
fn collections_are_generic() {
    const PET: &str = "module M;
        class Pet {
            readonly long legs;
            init(legs: long) { super.init(); _legs = legs; }
        }
        ";
    let c = c_of(&format!(
        "{PET}
        func f(p: Pet) -> long {{
            TOArray<Pet> pets = [p, p];
            pets.add(p);
            Pet first = pets.at(0);
            TODictionary<TOString, Pet> byName = [\"Rex\": p];
            Pet? rex = byName.object(forKey: \"Rex\");
            TOArray<TOString> words = \"a b\".components(separatedBy: \" \");
            TOArray<TOArray<TOString>> nested = [words];
            TOArray raw = pets;
            TOArray<Pet> back = raw;
            TOArray<Pet> mixed = [p, \"x\"];
            id any = raw.at(0);
            return first.legs + words.count() + nested.count() + back.count();
        }}"
    ))
    .c;
    // Erased: an element is an `id` in C.
    assert!(
        c.contains("id first = ((id (*)(id, SEL, int))to_msgSend)(pets, TO_sel_at_, 0);"),
        "{c}"
    );
    for (text, want) in [
        (
            "func f(p: Pet) { TOArray<Pet> a = []; a.add(\"x\"); }",
            "a value of type `TOString` is given where a `Pet` is expected",
        ),
        (
            "func f(p: Pet) { TOArray<TOString> a = [p]; }",
            "a value of type `TOArray<Pet>` is given where a `TOArray<TOString>` is expected",
        ),
        (
            "func f(a: TOArray<Pet>) { TOArray<TOObject> b = a; }",
            "a value of type `TOArray<Pet>` is given where a `TOArray<TOObject>` is expected",
        ),
        (
            "func f(a: TOArray<Pet>) { TOString s = a.at(0); }",
            "a value of type `Pet` is given where a `TOString` is expected",
        ),
        (
            "func f(a: TODictionary<TOString, Pet>) { Pet p = a.object(forKey: \"k\"); }",
            "may be nil",
        ),
        (
            "func f(a: TOArray<Pet, Pet>) { }",
            "takes 1 type argument, not 2",
        ),
        ("func f(a: TOString<Pet>) { }", "is not generic"),
        ("func f(a: TOArray<long>) { }", "an object type without `?`"),
        ("func f(a: TOArray<Pet?>) { }", "an object type without `?`"),
        ("class Box<T> { }", "come later"),
    ] {
        let e = error_of(&format!("{PET}{text}"));
        assert!(e.contains(want), "{text}\ngave: {e}");
    }
}

/// A module with methods that `main` sends, one that only a dead method
/// sends, one named only as a value, a property, and an extension
/// (ADR-0040).
const PRUNED: &str = "module P;
class A {
    long size;
    func used() -> long { return 1; }
    func dead() -> long { return self.chained(); }
    func chained() -> long { return 2; }
    func checked() {}
}
extension TOString { func shout() {} func whisper() {} }
func main() -> int {
    A a = A();
    \"x\".shout();
    bool b = a.respondsTo(#selector(checked));
    return (int)a.used();
}
";

#[test]
fn methods_record_the_selectors_they_name() {
    let out = c_of(PRUNED);
    for sel in ["used", "shout", "checked", "respondsTo:", "alloc", "init"] {
        assert!(out.mentions.contains(sel), "{sel} in {:?}", out.mentions);
    }
    assert!(!out.mentions.contains("chained"), "named only by `dead`");
    assert!(!out.mentions.contains("dead"), "a method's own selector");
    assert!(out.method_mentions["dead"].contains("chained"));
}

#[test]
fn only_the_methods_of_named_selectors_go_into_the_tables() {
    let out = c_of(PRUNED);
    let named = tobjc::named_selectors(&[&out, tobjc::foundation()]);
    for sel in ["used", "checked", "shout", "dealloc", "description"] {
        assert!(named.contains(sel), "{sel}");
    }
    for sel in ["dead", "chained", "whisper", "setSize:"] {
        assert!(!named.contains(sel), "{sel}");
    }
    let kept = tobjc::compile_keeping("t.to", PRUNED, &tobjc::no_imports, Some(&named))
        .unwrap_or_else(|e| panic!("{e}"));
    let c = &kept.c;
    for row in [
        "{TO_sel_used, (IMP)TO_imp_P_A_used},",
        "{TO_sel_checked, (IMP)TO_imp_P_A_checked},",
        "{TO_sel_shout, (IMP)TO_imp_P_TOString_shout},",
    ] {
        assert!(c.contains(row), "missing {row} in\n{c}");
    }
    for row in [
        "{TO_sel_dead,",
        "{TO_sel_chained,",
        "{TO_sel_whisper,",
        "{TO_sel_size,",
    ] {
        assert!(!c.contains(row), "kept {row} in\n{c}");
    }
    // The bodies are still written, and checked; nothing refers to them,
    // so the linker leaves them out.
    assert!(c.contains("static long TO_imp_P_A_dead(id self, SEL _cmd)"));
    assert!(c.contains("    0, 2, TO_methods_P_A, NULL"), "{c}");
    assert_eq!(kept.extensions[0].selectors, ["shout"]);
    assert_eq!(kept.interface, out.interface);
    // Without `keep`, every method stays.
    assert!(out.c.contains("{TO_sel_dead, (IMP)TO_imp_P_A_dead},"));
}

/// The fixes of ADR-0051: a `try` in a branch of `?:`, the type of a C
/// array's element, the C names of functions, and public initializers.
#[test]
fn try_in_a_branch_runs_only_when_chosen() {
    let c = c_of(
        "module M;\n\
         func f(_ x: int) throws -> int { if (x < 0) { throw TOError(message: \"no\"); } return x; }\n\
         func g(_ c: int) throws -> int { int y = c != 0 ? try f(c) : 0; return y; }\n\
         func h(_ c: int) throws -> int { return c != 0 ? 5 : try f(c); }\n",
    )
    .c;
    for part in [
        "    int y = 0;\n    if ((c != 0))\n    {\n        TO_val_0 = TO_fn_M_f(c);\n        if (to_error)\n",
        "    else\n    {\n        (y = 0);\n    }\n",
        "    if ((c != 0))\n    {\n        return 5;\n    }\n    else\n    {\n        TO_val_0 = TO_fn_M_f(c);\n",
    ] {
        assert!(c.contains(part), "missing:\n{part}\nin:\n{c}");
    }
    assert!(error_of("module M; func f() throws -> int { return 1; } func g(_ a: int*) throws { a[0] = 1 ? try f() : 2; }")
        .contains("needs a variable or a property"));
}

#[test]
fn elements_of_c_arrays_have_types() {
    let c = c_of(
        "module M;\n\
         func f() -> TOString { int pids[3]; pids[2] = 7; int n = 3; char *p = \"ab\"; return \"\\(pids[n-1]) \\(*p) \\(p)\"; }\n",
    )
    .c;
    assert!(
        c.contains("to_string_of_long((long)(pids[(n - 1)]))"),
        "{c}"
    );
    assert!(c.contains("to_string_of_long((long)(*(p)))"), "{c}");
    assert!(c.contains("to_string_of_cstring(p)"), "{c}");
}

#[test]
fn functions_have_names_of_their_own_in_c() {
    // `read` would clash with the C library's `read` of <unistd.h>.
    let out = c_of(
        "module M;\ncimport \"unistd.h\";\n\
         func read(_ x: int) -> int { return x + 1; }\n\
         private func twice(_ x: int) -> int { return read(x) * 2; }\n\
         func main() -> int { return twice(1); }\n",
    );
    for part in [
        "int TO_fn_M_read(int x)",
        "static int TO_fn_M_twice(int x)",
        "return (TO_fn_M_read(x) * 2);",
        "int main(void)",
    ] {
        assert!(out.c.contains(part), "missing:\n{part}\nin:\n{}", out.c);
    }
    let options = tricc::Options {
        include_dirs: vec![tobjc::runtime_dir(), "../os/user/include".into()],
        ..tricc::Options::default()
    };
    if let Err(e) = tricc::compile("m.c", &out.c, &options, tricc::Stage::Asm) {
        panic!("{e}\n{}", out.c);
    }
}

#[test]
fn an_initializer_of_a_public_class_is_public() {
    let out = c_of(
        "module M;\n\
         public class K { int v; init(v: int) { super.init(); _v = v; } \
         internal init(w: int) { super.init(); _v = w; } \
         private init(z: int) { super.init(); _v = z; } }\n",
    );
    assert!(
        out.interface.contains("public init(v: int);"),
        "{}",
        out.interface
    );
    assert!(!out.interface.contains("init(w"), "{}", out.interface);
    assert!(!out.interface.contains("init(z"), "{}", out.interface);
}

#[test]
fn a_closure_lowers_to_an_object_with_its_captures() {
    let out = c_of(
        "module M;\n\
         class A { int n; (() -> void)? next;\n\
           func go(_ by: TOString) {\n\
             int k = 2;\n\
             (int) -> int f = { (x: int) -> int in return x + k + _n; };\n\
             self.next = { [weak self] () in self?.go(by); };\n\
             _n = f(1);\n\
             self.make()(3);\n\
           }\n\
           func make() -> (int) -> void { return { (x: int) in }; }\n\
         }\n",
    );
    for part in [
        "struct TO_cl_M_0 {\n    struct TOClosure TO_head;\n    int k;\n    id self;\n};",
        "static int TO_cl_M_0_fn(id TO_c, int x) {\n    struct TO_cl_M_0 *TO_e = (struct TO_cl_M_0 *)TO_c;\n    id self = TO_e->self;",
        "    TO_e->k = k;\n    TO_e->self = to_retain(self);",
        "    to_clear(&TO_e->self);",
        "to_weak_store(&TO_e->self, self);",
        "    to_weak_store(&TO_e->self, 0);",
        "id f = TO_cl_M_0_new(k, ((id)self));",
        "((int (*)(id, int))((struct TOClosure *)f)->fn)(f, 1)",
        // One that captures nothing is static.
        "static struct TOClosure TO_cl_M_2 = {{&TO_cls_Foundation_TOClosure, -0t1}, (void *)TO_cl_M_2_fn, NULL};",
    ] {
        assert!(out.c.contains(part), "missing:\n{part}\nin:\n{}", out.c);
    }
    let options = tricc::Options {
        include_dirs: vec![tobjc::runtime_dir(), "../os/user/include".into()],
        ..tricc::Options::default()
    };
    if let Err(e) = tricc::compile("m.c", &out.c, &options, tricc::Stage::Asm) {
        panic!("{e}\n{}", out.c);
    }
}

#[test]
fn closures_are_checked() {
    let cases = [
        (
            "func f() { int n = 1; () -> void g = { () in n = 2; }; }",
            "`n` is captured by value",
        ),
        (
            "func f() { int n = 1; () -> void g = { () in n++; }; }",
            "`n` is captured by value",
        ),
        (
            "func f() { int n = 1; () -> void g = { () in int *p = &n; }; }",
            "`n` is captured by value",
        ),
        (
            "func f() { (int) -> int g = { (a: int) -> int in return a; }; g(); }",
            "takes 1 arguments, but 0 are given",
        ),
        (
            "func f() { (int) -> int g = { (a: long) -> int in return 1; }; }",
            "a value of type `(long) -> int` is given where a `(int) -> int` is expected",
        ),
        (
            "func f(_ g: (() -> void)?) { g(); }",
            "this `(() -> void)?` may be nil",
        ),
        (
            "func f() { () -> void g = { () in }; g.run(); }",
            "a closure, which is called as `f(…)`, does not respond to `run`",
        ),
        (
            "func f() { int n = 1; () -> void g = { [weak n] () in }; }",
            "`n` is not an object",
        ),
        (
            "func f() { () -> void g = { [weak z] () in }; }",
            "is not a local variable here",
        ),
        (
            "func f() { () -> void g = { [weak self] () in }; }",
            "`[weak self]` is for the closures of instance methods",
        ),
        (
            "func f() { () -> void g = { () throws in }; }",
            "a closure cannot throw yet",
        ),
        (
            "func h() throws {} func f() throws { () -> void g = { () in try h(); }; }",
            "this error is not caught",
        ),
        (
            "class A { func d() {} } class B : A { func d() { () -> void g = { () in super.d(); }; } }",
            "`super` cannot be used in a closure",
        ),
        (
            "class A { int n; func d() { () -> void g = { [weak self] () in _n = 1; }; } }",
            "`_n` is an instance variable of `self`, which is weak here",
        ),
        (
            "class A { int n; func dealloc() { () -> void g = { () in _n = 1; }; } }",
            "cannot capture `self`, which is being freed",
        ),
        (
            "() -> void g = { () in };",
            "a closure is written inside a function or a method",
        ),
    ];
    for (body, expected) in cases {
        let e = error_of(&format!("module M;\n{body}\n"));
        assert!(e.contains(expected), "{body}\n{e}");
    }
}

#[test]
fn an_interface_holds_function_types() {
    let toi = c_of(
        "module M;\n\
         public class K { public (int, TOString) -> trit by; init() { super.init(); } \
         public func on(_ f: ((int) -> void)?) -> () -> K { return { () -> K in return K(); }; } }\n",
    )
    .interface;
    for part in [
        "(int, TOString) -> trit by;",
        "on(_ f: ((int) -> void)?) -> () -> K;",
    ] {
        assert!(toi.contains(part), "{toi}");
    }
    let tokens = tobjc::lex::tokens(&toi).unwrap();
    let again = tobjc::parse::parse_interface(tokens, &["TOObject", "TOString"]).unwrap();
    assert_eq!(tobjc::interface::write(&again), toi);
}

/// A method and a field may name a class that comes later, and the C takes it as
/// an object.
#[test]
fn a_class_is_named_before_it_is_declared() {
    let out = c_of(
        "module T;
class A {
    weak B? friend;
    B other;
    func meet(_ b: B) -> B? { friend = b; return b.greeted(); }
}
class B {
    func greeted() -> B? { return self; }
}
func main() -> int {
    A a = A();
    a.other = B();
    a.meet(a.other)?.greeted();
    return 0;
}
",
    );
    assert!(
        out.c
            .contains("((id (*)(id, SEL, id))to_msgSend)(a, TO_sel_meet_"),
        "{}",
        out.c
    );
}

/// An `async` declaration starts a task that leaving the scope ends; the methods of
/// an actor are entered; both are in the interface (ADR-0115).
#[test]
fn tasks_and_actors_lower() {
    let out = c_of(
        "module T;
public actor Counter {
    private int n;
    public func add(_ k: int) -> int { n += k; return n; }
}
public frozen class Point { public readonly int x; }
public func each(_ f: async (int) -> void) { f(1); }
private func risky(_ n: int) throws -> int { return n; }
public func go(_ c: Counter) throws -> int {
    async int a = await c.add(2);
    async int b = try risky(3);
    async TOString s = \"a\";
    TOString t = await s;
    if (t.length() > 1) { return 0; }
    int n = try await b;
    return n + await a;
}
",
    );
    for part in [
        "id before = to_enter(self);\n    int r = TO_imp_T_Counter_add_(self, _cmd, a0);\n    to_leave(self, before);\n    return r;",
        "struct TOWork *a = to_start(",
        "*(int *)TO_r = ((int (*)(id))((struct TOClosure *)TO_c)->fn)(TO_c);",
        "to_retain(*(id *)to_await(s))",
        "TO_val_0 = (*(int *)to_await(b));\n    if (to_error)",
        "to_end(s);\n        to_end(b);\n        to_end(a);",
        "&TO_cls_Foundation_TOActor",
    ] {
        assert!(out.c.contains(part), "{part}\n{}", out.c);
    }
    for part in [
        "public actor Counter {",
        "public frozen class Point {",
        "each(_ f: async (int) -> void);",
    ] {
        assert!(out.interface.contains(part), "{}", out.interface);
    }
    let tokens = tobjc::lex::tokens(&out.interface).unwrap();
    let again = tobjc::parse::parse_interface(tokens, &["TOObject", "TOString"]).unwrap();
    assert_eq!(tobjc::interface::write(&again), out.interface);
}

/// What two threads could change at once does not go from one to another.
#[expect(clippy::too_many_lines, reason = "one case for each rule")]
#[test]
fn tasks_and_actors_are_checked() {
    let actor = "actor A { private int n; func m() -> int { return n; } func k(_ s: TOArray) {} func l() -> char * { return c\"\"; } } class B { int x; }";
    let cases = [
        (
            "func f(_ a: A) -> int { return a.m(); }",
            "`m` goes to the actor `A`, which may be busy: write `await`",
        ),
        (
            "func f(_ b: B) -> int { return await b.x; }",
            "nothing here is waited for",
        ),
        (
            "func f(_ a: A, b: TOArray) { await a.k(b); }",
            "takes a `TOArray`, which two threads could change at once",
        ),
        (
            "func f(_ a: A) { await a.l(); }",
            "gives a `char *`, which two threads",
        ),
        (
            "actor C { init(_ b: B) { super.init(); } } func f(_ b: B) { C c = C(b); }",
            "takes a `B`",
        ),
        (
            "func f(_ b: B) { async int n = b.x; }",
            "`b` is a `B`, which this task and the code around it could change",
        ),
        (
            "func f(_ x: id) { async () -> void g = async { () in x.hash(); }; }",
            "`x` is a `id`",
        ),
        (
            "func f(_ p: int *) { async int n = p[0]; }",
            "`p` is a `int *`",
        ),
        (
            "int n; func f() { async int m = n; }",
            "`n` is a variable of the module",
        ),
        (
            "int n; func f() { async () -> void g = async { () in () -> int h = { () -> int in return n; }; }; }",
            "`n` is a variable of the module",
        ),
        (
            "actor C { private int n; func f() { async int m = n; } }",
            "`n` belongs to the actor",
        ),
        (
            "actor C { private int n; func f() { n = 1; async int m = self.g(); } func g() -> int { return n; } }",
            "write `await` before it",
        ),
        (
            "class C { int n; func f() { async int m = _n; } }",
            "`self` is a `C`",
        ),
        (
            "func f() { async int m = 1; int k = m; }",
            "`m` is a task: `await m` gives its result",
        ),
        (
            "func f() { async int m = 1; () -> int g = { () -> int in return await m; }; }",
            "a closure cannot wait for the task `m`",
        ),
        (
            "func g() throws -> int { return 1; } func f() { async int m = try g(); int k = await m; }",
            "`m` may throw: mark the call with `try`",
        ),
        (
            "func g() throws -> int { return 1; } func f() { async int m = g(); }",
            "`g` may throw",
        ),
        (
            "func f() { () -> void g = { () in }; async () -> void h = g; }",
            "a value of type `() -> void` is given where a `async () -> void` is expected",
        ),
        ("frozen class F { int n; }", "has a setter"),
        (
            "frozen class F { readonly B b; }",
            "`b` of the frozen class `F` is a `B`, which may change",
        ),
        (
            "frozen class F { readonly weak A? a; }",
            "is `weak`, so it may change",
        ),
        (
            "frozen class F { private int n; func f() { n = 1; } }",
            "`n` belongs to a frozen class, so only an initializer sets it",
        ),
        (
            "frozen class F { private int n; func f() { int *p = &n; } }",
            "`n` belongs to a frozen class",
        ),
        (
            "frozen class F {} class G : F {}",
            "a class that inherits from a frozen class must be frozen",
        ),
        (
            "frozen class G : B {}",
            "a frozen class inherits only from a frozen class",
        ),
        ("actor C : B {}", "an actor has no superclass"),
        ("class C : A {}", "a class cannot inherit from an actor"),
    ];
    for (text, want) in cases {
        let e = error_of(&format!("module T;\n{actor}\n{text}\n"));
        assert!(e.contains(want), "{text}\n{e}");
    }
}
