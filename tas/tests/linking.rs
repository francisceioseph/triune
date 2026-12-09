//! Several files assembled to objects, linked by tld and run on TVM
//! (spec chapter 12).

use std::path::Path;

use tas::assemble_object;
use tisa::object::Object;
use tisa::object::SectionName::{Bss, Rodata, Text};
use tld::{Input, link};
use tvm::env::MinimalEnv;
use tvm::machine::{Config, Machine, Stop};

fn object(name: &str) -> Input {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("examples/linked");
    let source = std::fs::read_to_string(dir.join(name)).unwrap();
    let object = assemble_object(&source, &dir).unwrap_or_else(|e| panic!("{name}: {e:?}"));
    // Objects survive their text form unchanged.
    let object = Object::parse(&object.to_text("")).unwrap();
    Input {
        name: name.into(),
        object,
    }
}

#[test]
fn two_files_link_and_run() {
    let linked = link(&[object("main.s"), object("print.s")]).unwrap_or_else(|e| panic!("{e:?}"));
    let env = MinimalEnv::new(&b""[..], Vec::new(), Vec::new());
    let mut machine = Machine::boot(Config::default(), &linked.image, env).unwrap();
    let stop = machine.run(Some(10_000)).unwrap();
    let (_, stdout, _) = machine.into_env().into_inner();
    assert_eq!(
        String::from_utf8(stdout).unwrap(),
        "Hello from two files!\nBye\n"
    );
    assert_eq!(stop, Stop::Exit(2), "print counted its two calls in .bss");
}

#[test]
fn link_order_moves_sections() {
    let a = link(&[object("main.s"), object("print.s")]).unwrap();
    let b = link(&[object("print.s"), object("main.s")]).unwrap();
    assert_eq!(a.bases[0][&Text], 19_683);
    // print.s has 11 instructions: 33 trytes.
    assert_eq!(b.bases[1][&Text], b.bases[0][&Text] + 33);
    assert_ne!(a.image, b.image);
}

#[test]
fn a_missing_object_leaves_symbols_undefined() {
    let errors: Vec<String> = link(&[object("main.s")])
        .unwrap_err()
        .iter()
        .map(ToString::to_string)
        .collect();
    assert_eq!(
        errors,
        [
            "main.s: undefined symbol \"calls\"",
            "main.s: undefined symbol \"print\""
        ]
    );
}

/// The worked example of spec §12.5.
#[test]
fn the_example_of_chapter_12_holds() {
    let spec = include_str!("../../spec/12-objects-and-linking.md");
    let listing = spec
        .split("```\n")
        .find(|block| block.starts_with("TRIUNE-OBJECT 1"))
        .expect("§12.5 shows an object");
    let print = object("print.s");
    let ours = print.object.to_text("");
    assert_eq!(ours, listing, "the object of print.s");

    let linked = link(&[object("main.s"), print]).unwrap();
    let base = |i: usize, s| linked.bases[i][&s];
    assert_eq!(
        [base(0, Text), base(1, Text), base(0, Rodata), base(1, Bss)],
        [19_683, 19_722, 19_776, 19_824]
    );
    let memory = &linked.image.segments[0].data;
    let at = |addr: usize| {
        let i = addr - 19_683;
        let word = tisa::Word::from_trytes([memory[i], memory[i + 1], memory[i + 2]]);
        tisa::Instruction::decode(word).unwrap().to_string()
    };
    assert_eq!(at(19_737), "AUIPC t0, 0");
    assert_eq!(at(19_740), "ADDI t0, t0, 87");
}
