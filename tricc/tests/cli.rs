//! The `tricc` command, run as a separate process, and the M2 demo.

use std::path::PathBuf;
use std::process::Command;

use tisa::image::Image;
use tvm::env::MinimalEnv;
use tvm::machine::{Config, Machine, Stop};

fn tricc(args: &[&str]) -> std::process::Output {
    Command::new(env!("CARGO_BIN_EXE_tricc"))
        .args(args)
        .current_dir(env!("CARGO_MANIFEST_DIR"))
        .output()
        .expect("tricc runs")
}

fn scratch(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("tricc-cli-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    dir.join(name)
}

fn run_image(path: &PathBuf) -> (Stop, String) {
    let image = Image::parse(&std::fs::read_to_string(path).unwrap()).unwrap();
    let env = MinimalEnv::new(&b""[..], Vec::new(), Vec::new());
    let mut machine = Machine::boot(Config::default(), &image, env).unwrap();
    let stop = machine.run(Some(100_000_000)).unwrap();
    let (_, out, _) = machine.into_env().into_inner();
    (stop, String::from_utf8(out).unwrap())
}

const DEMO_OUTPUT: &str = "\
Hello from Tri-C on TRIUNE!

Balanced ternary:
  -4 = TT
  -1 = T
  2 = 1T
  5 = 1TT
  8 = 10T
  11 = 11T
  0h1Z = 100T = 26

Kleene logic (& is min, | is max, ~ negates):
  T & T = T   T | T = T   ~T = 1
  T & 0 = T   T | 0 = 0   ~T = 1
  T & 1 = T   T | 1 = 1   ~T = 1
  0 & T = T   0 | T = 0   ~0 = 0
  0 & 0 = 0   0 | 0 = 0   ~0 = 0
  0 & 1 = 0   0 | 1 = 1   ~0 = 0
  1 & T = T   1 | T = 1   ~1 = T
  1 & 0 = 0   1 | 0 = 1   ~1 = T
  1 & 1 = 1   1 | 1 = 1   ~1 = T

FNV-1a(\"a\") = 3826002220
20! = 2432902008176640000

Planets by moons: Venus(0) Earth(1) Mars(2) Neptune(16) Jupiter(95)
";

/// The demo of milestone M2: a freestanding C program compiled and run on TVM.
#[test]
fn the_demo_runs_on_tvm() {
    let image = scratch("demo.tim");
    let out = tricc(&["examples/demo.c", "-o", image.to_str().unwrap()]);
    assert_eq!(
        out.status.code(),
        Some(0),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    let (stop, stdout) = run_image(&image);
    assert_eq!(stop, Stop::Exit(0));
    assert_eq!(stdout, DEMO_OUTPUT);
}

#[test]
fn stops_at_each_stage() {
    let src = scratch("six.c");
    std::fs::write(&src, "#define SIX 6\nint main(void) { return SIX * 7; }\n").unwrap();
    let src = src.to_str().unwrap();
    let text = |args: &[&str]| {
        let out = tricc(args);
        assert_eq!(
            out.status.code(),
            Some(0),
            "{}",
            String::from_utf8_lossy(&out.stderr)
        );
        String::from_utf8(out.stdout).unwrap()
    };
    assert_eq!(text(&["-E", src]), "int main(void) { return 6 * 7; }\n");
    assert!(text(&["--emit=tokens", src]).contains("number 6"));
    assert!(text(&["--emit=ast", src]).contains("return 42:int"));
    assert!(text(&["--emit=ir-opt", src]).contains("ret 42"));
    let asm = scratch("six.s");
    text(&["-S", src, "-o", asm.to_str().unwrap()]);
    assert!(std::fs::read_to_string(&asm).unwrap().contains("LI a0, 42"));
    let obj = scratch("six.tob");
    text(&["-c", src, "-o", obj.to_str().unwrap()]);
    let image = scratch("six.tim");
    text(&[obj.to_str().unwrap(), "-o", image.to_str().unwrap()]);
    assert_eq!(run_image(&image).0, Stop::Exit(42));
}

#[test]
fn links_c_with_assembly() {
    let c = scratch("main.c");
    std::fs::write(
        &c,
        "int twice(int);\nint main(void) { return twice(21); }\n",
    )
    .unwrap();
    let s = scratch("twice.s");
    std::fs::write(
        &s,
        "        .global twice\ntwice:  ADD a0, a0, a0\n        RET\n",
    )
    .unwrap();
    let image = scratch("mixed.tim");
    let out = tricc(&[
        c.to_str().unwrap(),
        s.to_str().unwrap(),
        "-o",
        image.to_str().unwrap(),
    ]);
    assert_eq!(
        out.status.code(),
        Some(0),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    assert_eq!(run_image(&image).0, Stop::Exit(42));
}

#[test]
fn reports_errors_and_warnings() {
    let src = scratch("bad.c");
    std::fs::write(
        &src,
        "int main(void) {\n    int x = 1;\n    return x + y;\n}\n",
    )
    .unwrap();
    let out = tricc(&["-S", src.to_str().unwrap()]);
    assert_eq!(out.status.code(), Some(1));
    let err = String::from_utf8(out.stderr).unwrap();
    assert!(
        err.ends_with(
            "bad.c:3:16: error: y is not declared\n   3 |     return x + y;\n     |                ^\n"
        ),
        "{err}"
    );

    let src = scratch("warn.c");
    std::fs::write(
        &src,
        "int main(void) { int *p = 0; char *q = p; return q != 0; }\n",
    )
    .unwrap();
    let out = tricc(&[
        "-S",
        src.to_str().unwrap(),
        "-o",
        scratch("warn.s").to_str().unwrap(),
    ]);
    assert_eq!(out.status.code(), Some(0));
    assert!(
        String::from_utf8(out.stderr)
            .unwrap()
            .contains("warning: initialization: converting int * to char *")
    );

    let out = tricc(&["--emit=nothing", "x.c"]);
    assert_eq!(out.status.code(), Some(64));
    let out = tricc(&["missing.c"]);
    assert_eq!(out.status.code(), Some(74));
}
