//! The specification's examples written in assembly: TAS must produce the
//! words printed in the specification, and TVM must run them.

use tas::{assemble, disassemble};
use tisa::image::Image;
use tvm::env::MinimalEnv;
use tvm::machine::{Config, Machine, Stop};

/// Assembles `source` and runs it, returning the exit and standard output.
fn run(source: &str) -> (Stop, String) {
    let image = assemble(source).unwrap_or_else(|e| panic!("{e:?}")).image();
    let env = MinimalEnv::new(&b""[..], Vec::new(), Vec::new());
    let mut machine = Machine::boot(Config::default(), &image, env).unwrap();
    let stop = machine.run(Some(10_000_000)).unwrap();
    let (_, stdout, _) = machine.into_env().into_inner();
    (stop, String::from_utf8(stdout).unwrap())
}

/// The words of a routine assembled at the start of RAM.
fn words(source: &str) -> Vec<String> {
    let program = assemble(&format!(".entry 0h1000\n{source}")).unwrap_or_else(|e| panic!("{e:?}"));
    program
        .items
        .iter()
        .filter_map(|item| item.instruction)
        .map(|i| tisa::notation::Hept(i.encode().into()).to_string())
        .collect()
}

#[test]
fn hello_assembles_to_the_image_of_chapter_9() {
    let assembled = assemble(include_str!("../examples/hello.s"))
        .unwrap()
        .image();
    let spec = Image::parse(include_str!("../../tvm/examples/hello.tim")).unwrap();
    assert_eq!(assembled, spec);
    assert_eq!(
        run(include_str!("../examples/hello.s")),
        (Stop::Exit(0), "Hello, world!\n".into())
    );
}

#[test]
fn sum_assembles_to_the_words_of_chapter_5() {
    let source = "
sum:    LI      t0, 0
loop:   B3      a0, zero, done, done, +1
        ADD     t0, t0, a0
        ADDI    a0, a0, -1
        J       loop
done:   MV      a0, t0
        RET";
    assert_eq!(
        words(source),
        [
            "0hBZ1",
            "0h31940543",
            "0h5BB11",
            "0hZ55Z1",
            "0hX041",
            "0hB5Z1",
            "0h1042"
        ]
    );
}

#[test]
fn fnv1a_assembles_to_the_words_of_chapter_6() {
    let source = "
fnv1a:  LI      t0, 2166136261
        LI      t2, 16777619
loop:   B3      a1, zero, done, done, +1
        LO8U    t1, 0(a0)
        BXOR    t0, t0, t1
        BMULU   t0, t0, t2, 32
        ADDI    a0, a0, 1
        ADDI    a1, a1, -1
        J       loop
done:   MV      a0, t0
        RET";
    let spec = [
        "0h6NZZB51",
        "0h39YBBZ1",
        "0h15MD51",
        "0hBM8DDZ1",
        "0h32970643",
        "0h5C71",
        "0hCBB63",
        "0h15DBB66",
        "0h155Z1",
        "0hZ66Z1",
        "0hU041",
        "0hB5Z1",
        "0h1042",
    ];
    assert_eq!(words(source), spec);
}

#[test]
fn recursive_fibonacci_runs_on_tvm() {
    let (stop, out) = run(include_str!("../examples/fib.s"));
    assert_eq!(stop, Stop::Exit(0));
    let (mut a, mut b) = (0_u32, 1);
    let mut expected = Vec::new();
    for _ in 0..=20 {
        expected.push(a.to_string());
        (a, b) = (b, a + b);
    }
    let expected = expected.join("\n") + "\n";
    assert_eq!(out, expected);
}

/// The non-zero trytes of an image, by address.
fn memory(image: &Image) -> Vec<(i64, i16)> {
    let mut m: Vec<(i64, i16)> = image
        .segments
        .iter()
        .flat_map(|s| {
            s.data
                .iter()
                .enumerate()
                .map(move |(i, t)| (s.start.value() + i as i64, t.value()))
        })
        .filter(|&(_, v)| v != 0)
        .collect();
    m.sort_unstable();
    m
}

#[test]
fn disassembly_reassembles_to_the_same_memory() {
    for source in [
        include_str!("../examples/hello.s"),
        include_str!("../examples/fib.s"),
    ] {
        let image = assemble(source).unwrap().image();
        let text = disassemble(&image, "test");
        let again = assemble(&text)
            .unwrap_or_else(|e| panic!("{e:?}\n{text}"))
            .image();
        assert_eq!(memory(&again), memory(&image));
        assert_eq!(again.entry, image.entry);
    }
}

#[test]
fn image_text_parses_back() {
    let program = assemble(include_str!("../examples/fib.s")).unwrap();
    assert_eq!(
        Image::parse(&program.image_text("fib.s")).unwrap(),
        program.image()
    );
}

/// Extension "F" (spec chapter 13): the words of §13.9, the names of registers, which
/// are no words of the language elsewhere, and the numbers of the directives.
#[test]
fn real_numbers_assemble() {
    let text = "_start: FMV f1, f0\n FLD f2, 0(a0)\n FADD.D f1, f1, f2\n";
    assert_eq!(words(text), ["0h1A1", "0h52B6", "0h211A1"]);
    let labels = "f1: .word 0\n_start: LA a0, f1\n FLD F1, %lo(9)(a0)\n FSW g13, (a0)\n";
    assert_eq!(words(labels).len(), 4);
    let trytes = |text: &str| -> Vec<_> {
        let program = assemble(&format!(".entry 0h1000\n{text}")).expect("assembles");
        program.items.into_iter().flat_map(|i| i.trytes).collect()
    };
    let same = |a: &str, b: &str| assert_eq!(trytes(a), trytes(b), "{a}");
    same("_start: .tfloat 1", "_start: .word 0h7S0000000");
    same(
        "_start: .tfloat -inf, nan",
        "_start: .word -0hDDLLLLLLL, 0hDDDDDDDDD",
    );
    same(
        "_start: .tdouble 0t1.T, 2.5e-1",
        "_start: .tdouble 0t0.1T0p1, 0.25",
    );
    for wrong in [
        "_start: .word 0.5",
        "_start: .tfloat f1",
        "_start: FADD f1, f1, f1",
        "_start: FADD.D f1, a0, f1",
        "_start: FMV f14, f0",
        "_start: .tdouble 1.5x",
    ] {
        assert!(tas::assemble(wrong).is_err(), "{wrong}");
    }
}
