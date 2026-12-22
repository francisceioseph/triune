//! The machine is stopped after each write to the disk, and the file system
//! must be right every time (ADR-0084).

use std::cell::RefCell;
use std::io::{Cursor, Read, Seek, SeekFrom, Write};
use std::path::Path;
use std::rc::Rc;

use tos::mkfs::{self, Fs};
use tvm::device::Disk;
use tvm::machine::{Config, Stop};
use tvm::platform::System;

const RAM: usize = 4_782_969;
const LIMIT: u64 = 4_000_000_000;

/// Writes to a disk: where, in octets, and what.
type Writes = Rc<RefCell<Vec<(usize, Vec<u8>)>>>;

/// A disk that keeps a list of what was written to it, and refuses the writes
/// that `refuse` names, counted from 0.
struct Recorded {
    image: Cursor<Vec<u8>>,
    writes: Writes,
    count: usize,
    refuse: Box<dyn Fn(usize) -> bool>,
}

impl Read for Recorded {
    fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
        self.image.read(buf)
    }
}

impl Write for Recorded {
    fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
        self.count += 1;
        if (self.refuse)(self.count - 1) {
            return Err(std::io::Error::other("refused"));
        }
        let at = usize::try_from(self.image.position()).expect("an offset");
        self.writes.borrow_mut().push((at, buf.to_vec()));
        self.image.write(buf)
    }
    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

impl Seek for Recorded {
    fn seek(&mut self, pos: SeekFrom) -> std::io::Result<u64> {
        self.image.seek(pos)
    }
}

/// A small disk whose shell is the program `name` of `tests/posix/`.
fn disk(name: &str) -> Vec<u8> {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join(format!("tests/posix/{name}.c"));
    let program = tos::objc_c_program(&path).unwrap_or_else(|e| panic!("{}", e.join("\n")));
    let mut fs = Fs::new(400, 100);
    fs.add_device("/dev/console", 1).unwrap();
    fs.add_file("/bin/init", &tos::program("init").unwrap().to_octets())
        .unwrap();
    fs.add_file("/bin/sh", &program.to_octets()).unwrap();
    fs.image().unwrap()
}

/// Runs the machine on `image` for `limit` instructions. Returns how it
/// stopped, its output, and what it wrote to the disk.
fn run(
    image: &[u8],
    limit: u64,
    refuse: Box<dyn Fn(usize) -> bool>,
) -> (Stop, String, Vec<(usize, Vec<u8>)>) {
    let writes = Writes::default();
    let recorded = Recorded {
        image: Cursor::new(image.to_vec()),
        writes: Rc::clone(&writes),
        count: 0,
        refuse,
    };
    let kernel = tos::kernel().unwrap_or_else(|e| panic!("{}", e.join("\n")));
    let mut system = System::boot(
        Config { ram_size: RAM },
        &tos::firmware().unwrap(),
        Some(&kernel),
        Cursor::new(Vec::new()),
        Vec::new(),
    )
    .expect("boots");
    let mut disk = Disk::new(Box::new(recorded)).expect("a disk");
    disk.set_latency(500); // so that processes meet at each transfer (ADR-0087)
    system.attach_disk(disk);
    // TVM tells of a write that the host refuses, once the command has failed:
    // the machine goes on.
    let stop = loop {
        match system.run(Some(limit)) {
            Ok(stop) => break stop,
            Err(e) => assert_eq!(e.to_string(), "refused"),
        }
    };
    let output = String::from_utf8_lossy(&system.into_output()).into_owned();
    let writes = writes.borrow().clone();
    (stop, output, writes)
}

fn apply(image: &mut [u8], (at, octets): &(usize, Vec<u8>)) {
    image[*at..][..octets.len()].copy_from_slice(octets);
}

/// The letter of `/now/data`, which is whole, or `None` before there is one.
fn letter(image: &[u8]) -> Option<char> {
    let data = mkfs::read(image, "/now/data")?;
    assert_eq!(data.len(), 6000);
    assert!(data.iter().all(|&o| o == data[0]), "a mix of two files");
    Some(char::from(data[0]))
}

/// What a stop left in `image`, once the journal is in place, has nothing
/// wrong but files that were open without a name. Returns the letter.
fn right(image: &[u8], when: &str) -> Option<char> {
    let mut image = image.to_vec();
    mkfs::recover(&mut image);
    let mut wrong = mkfs::check(&image);
    wrong.retain(|w| !w.ends_with(mkfs::NO_NAME));
    assert_eq!(wrong, [""; 0], "{when}");
    letter(&image)
}

#[test]
fn a_stop_after_any_write_leaves_whole_calls() {
    let start = disk("crash");
    let (stop, output, writes) = run(&start, LIMIT, Box::new(|_| false));
    assert_eq!(stop, Stop::Exit(0), "{output}");
    assert!(output.ends_with("done\n"), "{output}");
    assert!(writes.len() > 1000, "only {} writes", writes.len());

    let mut image = start;
    let mut last = None;
    let mut to_boot = Vec::new();
    for (n, write) in writes.iter().enumerate() {
        // Half of the write, from either end.
        let half = write.1.len() / 2;
        for part in [0..half, half..write.1.len()] {
            let mut torn = image.clone();
            apply(&mut torn, &(write.0 + part.start, write.1[part].to_vec()));
            right(&torn, &format!("half of write {n}"));
        }
        apply(&mut image, write);
        let found = right(&image, &format!("after write {n}"));
        assert!(found >= last, "went back from {last:?} to {found:?}");
        last = found;
        if n % 149 == 0 && found.is_some() {
            to_boot.push((n, found, image.clone()));
        }
    }
    assert_eq!(last, Some('t'));
    assert_eq!(mkfs::check(&image), [""; 0]);

    // The kernel does what `recover` does, and frees what has no name. It may
    // be stopped while it does.
    for (n, found, mut image) in to_boot {
        let (stop, output, writes) = run(&image, LIMIT, Box::new(|_| false));
        assert_eq!(stop, Stop::Exit(0), "{output}");
        let letter = found.expect("a letter");
        assert!(
            output.ends_with(&format!("found {letter}\nthen z\n")),
            "after write {n}: {output}"
        );
        for write in &writes {
            apply(&mut image, write);
            right_or_new(&image, letter);
        }
        assert_eq!(mkfs::check(&image), [""; 0], "after write {n}");
    }
}

/// As [`right`], while the second run writes over the file in two calls.
fn right_or_new(image: &[u8], letter: char) {
    let mut image = image.to_vec();
    mkfs::recover(&mut image);
    let mut wrong = mkfs::check(&image);
    wrong.retain(|w| !w.ends_with(mkfs::NO_NAME));
    assert_eq!(wrong, [""; 0]);
    let data = mkfs::read(&image, "/now/data").expect("the file");
    let old = data.len() == 6000 && data.iter().all(|&o| char::from(o) == letter);
    let new = data.iter().all(|&o| o == b'z');
    assert!(old || new);
}

/// What `fsync` has kept is there whenever the machine stops after it.
#[test]
fn fsync_keeps_what_was_written() {
    let start = disk("crash");
    let mut seen = 0;
    for limit in (1..=12).map(|n| n * 3_000_000) {
        let (_, output, writes) = run(&start, limit, Box::new(|_| false));
        let mut image = start.clone();
        for write in &writes {
            apply(&mut image, write);
        }
        let found = right(&image, "at a limit");
        if let Some(line) = output.lines().rfind(|l| l.starts_with("kept ")) {
            seen += 1;
            let kept = line.chars().last();
            assert!(found >= kept, "kept {kept:?}, found {found:?}");
        }
    }
    assert!(seen > 3, "the limits are too small: {seen}");
}

/// A disk that refuses some writes makes calls fail, and what is on it stays
/// right: a transaction in the log is copied again, and one that did not get
/// there is tried again.
#[test]
fn a_disk_that_refuses_writes_stays_right() {
    let start = disk("crash");
    let (mut done, mut failed) = (0, 0);
    for (first, n) in (0..40).map(|i| (i * 31 + 3, 1 + i % 4 * 40)) {
        let refuse = move |k: usize| (first..first + n).contains(&k);
        let (stop, output, writes) = run(&start, LIMIT, Box::new(refuse));
        let when = format!("refused {n} writes from {first}: {output}");
        if output.ends_with("done\n") {
            assert_eq!(stop, Stop::Exit(0), "{when}");
            done += 1;
        } else {
            assert!(output.contains("Input/output error"), "{when}");
            failed += 1;
        }
        let mut image = start.clone();
        for write in &writes {
            apply(&mut image, write);
            right(&image, &when);
        }
    }
    assert!(done > 0 && failed > 0, "{done} done, {failed} failed");
}
