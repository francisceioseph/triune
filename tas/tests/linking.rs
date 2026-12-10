//! Several files assembled to objects, linked by tld and run on TVM
//! (spec chapter 12).

use std::path::Path;

use tas::assemble_object;
use tisa::object::Object;
use tisa::object::SectionName;
use tld::{Input, collect, link};
use tvm::env::MinimalEnv;
use tvm::machine::{Config, Machine, Stop};

const TEXT: SectionName = SectionName::TEXT;
const RODATA: SectionName = SectionName::RODATA;
const BSS: SectionName = SectionName::BSS;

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
    assert_eq!(a.bases[0][&TEXT], 19_683);
    // print.s has 11 instructions: 33 trytes.
    assert_eq!(b.bases[1][&TEXT], b.bases[0][&TEXT] + 33);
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
    let base = |i: usize, s: SectionName| linked.bases[i][&s];
    assert_eq!(
        [base(0, TEXT), base(1, TEXT), base(0, RODATA), base(1, BSS)],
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

/// One file with a section per routine and per string: `_start` calls
/// `print` in another section of the same file, and collection leaves out
/// `unused` and its string (spec §10.7, §12.4).
#[test]
fn sections_of_one_file_link_and_collect() {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("examples/linked");
    let source = r#"
        .include "sys.inc"
        .section .text.start
_start:
        LA      a0, hello
        LI      a1, 3
        CALL    print
        LI      a0, 0
        syscall SYS_EXIT

        .section .text.unused
unused:
        LA      a0, bye
        J       print

        .section .text.print
print:
        ADDI    a2, a1, 0
        ADDI    a1, a0, 0
        LI      a0, 1
        syscall SYS_WRITE
        RET

        .section .rodata.hello
hello:  .ascii  "hi\n"
        .section .rodata.bye
bye:    .ascii  "bye\n"
"#;
    let object = assemble_object(source, &dir).unwrap_or_else(|e| panic!("{e:?}"));
    let names: Vec<String> = object.sections.iter().map(|s| s.name.to_string()).collect();
    assert_eq!(
        names,
        [
            ".text.start",
            ".text.unused",
            ".text.print",
            ".rodata.hello",
            ".rodata.bye"
        ],
        "the plain .text is empty and left out"
    );
    let calls: Vec<String> = object
        .relocs
        .iter()
        .filter(|r| r.kind == tisa::object::RelocKind::Jal)
        .map(|r| format!("{} {}", r.section, r.target))
        .collect();
    assert_eq!(
        calls,
        [".text.start .text.print", ".text.unused .text.print"],
        "a call to another section of the file is a relocation"
    );
    let input = Input {
        name: "one.s".into(),
        object: Object::parse(&object.to_text("")).unwrap(),
    };
    let whole = link(core::slice::from_ref(&input)).unwrap();
    let collected = collect(&[input]);
    let names: Vec<String> = collected[0]
        .object
        .sections
        .iter()
        .map(|s| s.name.to_string())
        .collect();
    assert_eq!(names, [".text.start", ".text.print", ".rodata.hello"]);
    let linked = link(&collected).unwrap();
    let size = |l: &tld::Linked| l.image.segments.iter().map(|s| s.data.len()).sum::<usize>();
    assert!(size(&linked) < size(&whole));
    let env = MinimalEnv::new(&b""[..], Vec::new(), Vec::new());
    let mut machine = Machine::boot(Config::default(), &linked.image, env).unwrap();
    assert_eq!(machine.run(Some(1_000)).unwrap(), Stop::Exit(0));
    let (_, stdout, _) = machine.into_env().into_inner();
    assert_eq!(String::from_utf8(stdout).unwrap(), "hi\n");
}
