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
    func move(to place: id, _ fast: bool) {}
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
    rex.release();
    return (int)n;
}
";

fn c_of(text: &str) -> tobjc::Output {
    tobjc::compile("t.to", text).unwrap_or_else(|e| panic!("{e}"))
}

fn error_of(text: &str) -> String {
    match tobjc::compile("t.to", text) {
        Ok(out) => panic!("compiled:\n{}", out.c),
        Err(e) => e,
    }
}

#[test]
fn a_module_lowers_to_c_that_tricc_compiles() {
    let out = c_of(ZOO);
    let options = tricc::Options {
        include_dirs: vec![tobjc::runtime_dir()],
    };
    if let Err(e) = tricc::compile("zoo.c", &out.c, &options, tricc::Stage::Asm) {
        panic!("{e}\n{}", out.c);
    }
}

#[test]
fn the_c_holds_classes_methods_and_messages() {
    let c = c_of(ZOO).c;
    for part in [
        "struct Zoo_Animal {\n    struct TOObject super;\n    id _name;\n    long _legs;\n    long serial;\n};",
        "struct Zoo_Dog {\n    struct Zoo_Animal super;\n};",
        "static id TO_imp_Zoo_Animal_initWithName_legs_(struct Zoo_Animal *self, SEL _cmd, id name, long legs)",
        "static void TO_imp_Zoo_Animal_moveWithTo__(struct Zoo_Animal *self, SEL _cmd, id place, _Bool fast)",
        "static id TO_cimp_Zoo_Animal_kingdom(Class self, SEL _cmd)",
        "(self->_legs = legs);",
        "(self->serial = 0);",
        "TO_dealloc_end:",
        "struct TOClass TO_cls_Zoo_Dog = {\n    &TO_meta_Zoo_Dog, -0t1, &TO_cls_Zoo_Animal, \"Dog\",",
        "((void (*)(id, SEL, id, _Bool))to_msgSend)(rex, TO_sel_moveWithTo__, ((id)0), 1);",
        "((void (*)(id, SEL, id))to_msgSend)(rex, TO_sel_setName_, ((id)&TO_str_Zoo_",
        "to_super(&TO_super, (id)self, TO_cls_Zoo_Dog.superclass), TO_sel_speak)",
        "static struct TOString TO_str_Zoo_0 = {{&TO_cls_Foundation_TOString, -0t1}, 3, \"...\"};",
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
        "release",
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
             class B { func go() -> id { return nil; } } func g(x: id) { x.go(); }",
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
        ("module M; func g() { [nil go]; }", "no class declares `go`"),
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
