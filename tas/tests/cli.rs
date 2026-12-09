//! The `tas` command, run as a separate process.

use std::process::Command;

fn tas(args: &[&str]) -> std::process::Output {
    Command::new(env!("CARGO_BIN_EXE_tas"))
        .args(args)
        .current_dir(env!("CARGO_MANIFEST_DIR"))
        .output()
        .expect("tas runs")
}

#[test]
fn assembles_and_disassembles() {
    let out = tas(&["examples/hello.s"]);
    assert_eq!(out.status.code(), Some(0));
    let text = String::from_utf8(out.stdout).unwrap();
    assert!(text.starts_with("TRIUNE-IMAGE 1\n"));
    assert!(
        text.contains("w 0h652        #   10  AUIPC a1, 0"),
        "{text}"
    );

    let out = tas(&["-c", "examples/linked/print.s"]);
    assert_eq!(out.status.code(), Some(0));
    let text = String::from_utf8(out.stdout).unwrap();
    assert!(text.starts_with("TRIUNE-OBJECT 1\n"), "{text}");
    assert!(text.contains("reloc .text 15 pcrel .bss 0"), "{text}");

    let out = tas(&["-d", "../tvm/examples/hello.tim"]);
    assert_eq!(out.status.code(), Some(0));
    assert!(String::from_utf8(out.stdout).unwrap().contains("ECALL"));
}

#[test]
fn reports_errors_with_file_and_line() {
    let dir = std::env::temp_dir().join(format!("tas-cli-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let bad = dir.join("bad.s");
    std::fs::write(&bad, "_start: NOP\n  FOO a0\n").unwrap();
    let out = tas(&[bad.to_str().unwrap()]);
    assert_eq!(out.status.code(), Some(1));
    let err = String::from_utf8(out.stderr).unwrap();
    assert!(
        err.ends_with("bad.s:2: error: unknown instruction FOO\n"),
        "{err}"
    );
    std::fs::remove_dir_all(&dir).unwrap();
    assert_eq!(tas(&[]).status.code(), Some(64));
}
