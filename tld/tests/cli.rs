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
    assert_eq!(std::fs::read(&path).unwrap().len(), 48 + 2 * 3);
    std::fs::remove_dir_all(&dir).unwrap();
}
