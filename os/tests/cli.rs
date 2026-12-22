//! Runs the `tos` command: `tos run` builds the system, boots it with the
//! console on standard input and output, keeps the disk between runs, and
//! exits with the machine's status.

use std::io::Write;
use std::path::PathBuf;
use std::process::{Command, Output, Stdio};

/// Runs `tos run` with `args` and `input` on standard input.
fn tos_run(args: &[&str], input: &str) -> Output {
    let mut child = Command::new(env!("CARGO_BIN_EXE_tos"))
        .arg("run")
        .args(args)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("tos runs");
    child
        .stdin
        .take()
        .expect("a pipe")
        .write_all(input.as_bytes())
        .expect("input written");
    child.wait_with_output().expect("tos ends")
}

/// What the session wrote after the kernel's two lines and the motd.
fn session(output: &Output) -> String {
    let text = String::from_utf8_lossy(&output.stdout);
    text.splitn(5, '\n').nth(4).unwrap_or("").to_owned()
}

#[test]
fn tos_run_boots_the_system_and_keeps_its_disk() {
    let dir: PathBuf = std::env::temp_dir().join(format!("tos-run-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let d = dir.to_str().expect("a UTF-8 path");

    let first = tos_run(
        &["--epoch", "1765324800", "--no-realtime", d],
        "echo hi\ndate +%F\necho kept > /tmp/f\nexit 3\n",
    );
    assert_eq!(first.status.code(), Some(3), "{first:?}");
    assert_eq!(
        session(&first),
        "/home/me $ echo hi\nhi\n/home/me $ date +%F\n2025-12-10\n/home/me $ echo kept > /tmp/f\n/home/me $ exit 3\n"
    );

    let second = tos_run(&[d], "cat /tmp/f\n");
    assert_eq!(second.status.code(), Some(0), "{second:?}");
    assert_eq!(
        session(&second),
        "/home/me $ cat /tmp/f\nkept\n/home/me $ \n"
    );

    let fresh = tos_run(&["--fresh", d], "cat /tmp/f\n");
    assert_eq!(fresh.status.code(), Some(1), "{fresh:?}");
    assert_eq!(
        session(&fresh),
        "/home/me $ cat /tmp/f\ncat: /tmp/f: No such file or directory\n/home/me $ \n"
    );

    // A disk of another format, as one from before ADR-0044, is built
    // again, with a warning, and kept.
    std::fs::write(dir.join("disk.img"), b"not a disk").expect("written");
    let old = tos_run(&[d], "echo new\n");
    assert_eq!(old.status.code(), Some(0), "{old:?}");
    assert!(
        String::from_utf8_lossy(&old.stderr).contains("is not a disk of this version"),
        "{old:?}"
    );
    assert_eq!(session(&old), "/home/me $ echo new\nnew\n/home/me $ \n");
    let kept = std::fs::read(dir.join("disk.old1.img")).expect("the old disk is kept");
    assert_eq!(kept, b"not a disk");

    let image = dir.join("disk.img");
    let fsck = || {
        Command::new(env!("CARGO_BIN_EXE_tos"))
            .arg("fsck")
            .arg(&image)
            .output()
            .expect("runs")
    };
    let right = fsck();
    assert_eq!(right.status.code(), Some(0), "{right:?}");
    assert!(right.stdout.ends_with(b"disk.img: right\n"), "{right:?}");
    let mut octets = std::fs::read(&image).expect("the disk");
    // The map says that the disk's last block is used.
    let inodes = 3 + tos::mkfs::LOG_BLOCKS;
    let map = (inodes + tos::DISK_INODES.div_ceil(tos::mkfs::IPB)) * 2 * tos::mkfs::BLOCK;
    assert_eq!(octets[map], 1, "block 0 is used");
    octets[map + 2 * 6560] = 1;
    std::fs::write(&image, octets).expect("written");
    let wrong = fsck();
    assert_eq!(wrong.status.code(), Some(1), "{wrong:?}");
    assert!(
        String::from_utf8_lossy(&wrong.stdout).contains("block 6560 is marked 1"),
        "{wrong:?}"
    );

    let bad = tos_run(&["--nope"], "");
    assert_eq!(bad.status.code(), Some(64));
    let _ = std::fs::remove_dir_all(&dir);
}
