//! The `tvm` command, run as a separate process.

use std::process::Command;

fn tvm(args: &[&str]) -> std::process::Output {
    Command::new(env!("CARGO_BIN_EXE_tvm"))
        .args(args)
        .current_dir(env!("CARGO_MANIFEST_DIR"))
        .output()
        .expect("tvm runs")
}

#[test]
fn runs_hello_world() {
    let out = tvm(&["examples/hello.tim"]);
    assert_eq!(out.status.code(), Some(0));
    assert_eq!(out.stdout, b"Hello, world!\n");
}

#[test]
fn trace_lists_each_instruction() {
    let out = tvm(&["--trace", "examples/hello.tim"]);
    let trace = String::from_utf8(out.stderr).unwrap();
    assert_eq!(trace.lines().count(), 9);
    assert!(trace.lines().next().unwrap().ends_with("ADDI a5, zero, 2"));
}

#[test]
fn reports_errors_with_distinct_statuses() {
    assert_eq!(tvm(&[]).status.code(), Some(64));
    assert_eq!(
        tvm(&["--ram", "1000", "examples/hello.tim"]).status.code(),
        Some(65)
    );
    assert_eq!(
        tvm(&["--max-steps", "3", "examples/hello.tim"])
            .status
            .code(),
        Some(75)
    );
    assert_eq!(tvm(&["no-such-file.tim"]).status.code(), Some(74));
}

/// `--cable` needs the full platform, and a folder that is there or can be made.
#[test]
fn a_cable_is_for_the_full_platform() {
    let out = tvm(&["--cable", "x", "examples/hello.tim"]);
    assert_eq!(out.status.code(), Some(64));
}
