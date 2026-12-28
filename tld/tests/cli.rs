//! The `tld` command, run as a separate process.

use std::process::Command;

fn tld(args: &[&str]) -> std::process::Output {
    Command::new(env!("CARGO_BIN_EXE_tld"))
        .args(args)
        .output()
        .expect("tld runs")
}

#[test]
fn links_objects_into_an_image() {
    let dir = std::env::temp_dir().join(format!("tld-cli-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    // main calls f, which lib defines: JAL ra, f and JALR zero, ra, 0.
    let main = dir.join("main.tob");
    std::fs::write(
        &main,
        "TRIUNE-OBJECT 1\nsection .text 3 3\nw 0h41\nsymbol _start local .text 0\nextern f\nreloc .text 0 jal f 0\nentry .text 0\n",
    )
    .unwrap();
    let lib = dir.join("lib.tob");
    std::fs::write(
        &lib,
        "TRIUNE-OBJECT 1\nsection .text 3 3\nw 0h1042\nsymbol f global .text 0\n",
    )
    .unwrap();

    let out = tld(&[main.to_str().unwrap(), lib.to_str().unwrap()]);
    assert_eq!(out.status.code(), Some(0));
    let text = String::from_utf8(out.stdout).unwrap();
    assert!(
        text.starts_with("# Linked by tld from main.tob, lib.tob.\nTRIUNE-IMAGE 1\n"),
        "{text}"
    );
    let image = tisa::image::Image::parse(&text).unwrap();
    assert_eq!(image.entry.value(), 19_683);

    let out = tld(&[main.to_str().unwrap()]);
    assert_eq!(out.status.code(), Some(1));
    let err = String::from_utf8(out.stderr).unwrap();
    assert!(err.ends_with("main.tob: undefined symbol \"f\"\n"), "{err}");

    std::fs::remove_dir_all(&dir).unwrap();
    assert_eq!(tld(&[]).status.code(), Some(64));
}

#[test]
fn links_objects_into_an_executable() {
    let dir = std::env::temp_dir().join(format!("tld-cli-exec-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let main = dir.join("main.tob");
    std::fs::write(
        &main,
        "TRIUNE-OBJECT 1\nsection .text 3 3\nw 0h91\nsymbol _start local .text 0\nentry .text 0\nsection .bss 9 3\n",
    )
    .unwrap();
    let out = tld(&["--exec", main.to_str().unwrap()]);
    assert_eq!(out.status.code(), Some(0));
    let exec = tisa::exec::Executable::from_octets(&out.stdout).unwrap();
    assert_eq!(exec.text.len(), 3);
    assert_eq!(exec.data_base.value(), 21_870);
    assert_eq!(
        exec.bss_size, 27,
        "from 21 870 to the end of .bss at 21 897"
    );

    let path = dir.join("prog");
    let out = tld(&["-x", "--text", "0h1001", main.to_str().unwrap()]);
    assert_eq!(out.status.code(), Some(1));
    let out = tld(&["-x", "-o", path.to_str().unwrap(), main.to_str().unwrap()]);
    assert_eq!(out.status.code(), Some(0));
    assert_eq!(std::fs::read(&path).unwrap().len(), 168 + 2 * 3);
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn links_a_library_and_a_program_that_uses_it() {
    let dir = std::env::temp_dir().join(format!("tld-cli-lib-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let path = |name: &str| dir.join(name).to_str().unwrap().to_owned();
    std::fs::write(
        path("f.tob"),
        "TRIUNE-OBJECT 1\nsection .text 3 3\nw 0h91\nsymbol f global .text 0\n",
    )
    .unwrap();
    std::fs::write(
        path("main.tob"),
        "TRIUNE-OBJECT 1\nsection .text 3 3\nw 0h91\nsymbol _start local .text 0\n\
         entry .text 0\nextern f\nsection .data 3 3\nreloc .data 0 word f 0\n",
    )
    .unwrap();
    let (f, main, lib, syms, prog) = (
        path("f.tob"),
        path("main.tob"),
        path("libf"),
        path("libf.sym"),
        path("prog"),
    );
    let made = tld(&[
        "--library",
        "libf",
        "--symbols",
        &syms,
        "--text",
        "0h3400000",
        "-o",
        &lib,
        &f,
    ]);
    assert_eq!(made.status.code(), Some(0), "{made:?}");
    let out = tld(&["-x", "--uses", &syms, "-o", &prog, &main]);
    assert_eq!(out.status.code(), Some(0), "{out:?}");
    let read = |p: &str| {
        tisa::exec::Executable::from_octets(&std::fs::read(p).unwrap()).expect("an executable")
    };
    assert_eq!(read(&prog).uses[0].stamp, read(&lib).stamp);
    let out = tld(&["-x", "-o", &prog, &main]);
    assert_eq!(out.status.code(), Some(1), "f is not defined");
    let out = tld(&["--uses", &syms, &main]);
    assert_eq!(out.status.code(), Some(64), "an image uses no library");
    std::fs::remove_dir_all(&dir).unwrap();
}

/// A map says where each name and line is, and code without lines has none.
#[test]
fn writes_a_map_for_a_debugger() {
    let dir = std::env::temp_dir().join(format!("tld-cli-map-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let main = dir.join("main.tob");
    std::fs::write(
        &main,
        "TRIUNE-OBJECT 1\nsection .text 9 3\nw 0h91 0h91 0h91\nsymbol _start local .text 0\nsymbol __B12x local .text 3\nentry .text 0\nfile a%20b.c\nline .text 0 0 4\nline .text 6 0 5\n",
    )
    .unwrap();
    let other = dir.join("other.tob");
    std::fs::write(
        &other,
        "TRIUNE-OBJECT 1\nsection .text 3 3\nw 0h91\nsymbol f global .text 0\n",
    )
    .unwrap();
    let map = dir.join("map");
    let files = [main.to_str().unwrap(), other.to_str().unwrap()];
    let expected = "TRIUNE-MAP 1
symbol 19683 _start 0
symbol 19692 f
file a%20b.c
line 19683 0 4
line 19689 0 5
line 19692 0 0
";
    for exec in [&["--exec"][..], &[]] {
        let mut args = vec!["--debug-map", map.to_str().unwrap()];
        args.extend(exec);
        args.extend(files);
        assert_eq!(tld(&args).status.code(), Some(0));
        assert_eq!(std::fs::read_to_string(&map).unwrap(), expected);
    }
    std::fs::remove_dir_all(&dir).unwrap();
}
