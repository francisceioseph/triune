//! Checks the POSIX calls of milestone M10 from C programs, each run as the
//! shell that `init` starts, with the environment `init` gives it.

use std::cell::RefCell;
use std::collections::VecDeque;
use std::io::Cursor;
use std::path::Path;
use std::rc::Rc;

use tos::mkfs::Fs;
use tvm::device::{Arrival, Disk, Input};
use tvm::machine::{Config, Stop};
use tvm::platform::System;
use tvm::screen::WIDTH_PIXELS;

/// No program here needs more instructions than this.
const LIMIT: u64 = 100_000_000;

/// RAM for the tests: 3¹⁴ trytes, 2187 pages.
const RAM: usize = 4_782_969;

/// Boots Triune OS with the C program `os/tests/posix/NAME.c` as the shell
/// that `init` starts; returns how the machine stopped and what the program
/// wrote.
fn run(name: &str) -> (Stop, String) {
    run_at(name, 0)
}

/// Runs as `run` does, with the real-time clock at `epoch` seconds since
/// 1970 at reset.
fn run_at(name: &str, epoch: i64) -> (Stop, String) {
    run_with(name, epoch, |system| system.run(Some(LIMIT)))
}

/// Runs as `run_at` does, with `drive` running the machine.
fn run_with(
    name: &str,
    epoch: i64,
    drive: impl FnOnce(&mut System<Typed, Vec<u8>>) -> std::io::Result<Stop>,
) -> (Stop, String) {
    run_typing(name, epoch, b"", |system, _| drive(system))
}

/// Console input that a test types, as on a terminal: when nothing is
/// left, nothing more arrives. The test keeps a handle to type more.
#[derive(Clone)]
struct Typed(Rc<RefCell<VecDeque<u8>>>);

impl Typed {
    fn type_in(&self, octets: &[u8]) {
        self.0.borrow_mut().extend(octets);
    }
}

impl Input for Typed {
    fn next(&mut self, _wait: bool) -> std::io::Result<Arrival> {
        Ok(self
            .0
            .borrow_mut()
            .pop_front()
            .map_or(Arrival::NotYet, Arrival::Octet))
    }
}

/// Runs as `run_with` does, with `typed` as the console's input.
fn run_typing(
    name: &str,
    epoch: i64,
    typed: &[u8],
    drive: impl FnOnce(&mut System<Typed, Vec<u8>>, &Typed) -> std::io::Result<Stop>,
) -> (Stop, String) {
    let path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/posix")
        .join(format!("{name}.c"));
    let program = tos::objc_c_program(&path).unwrap_or_else(|e| panic!("{}", e.join("\n")));
    run_program(&program, epoch, typed, drive)
}

/// Runs as `run_typing` does, with `program` as the shell.
fn run_program(
    program: &tisa::exec::Executable,
    epoch: i64,
    typed: &[u8],
    drive: impl FnOnce(&mut System<Typed, Vec<u8>>, &Typed) -> std::io::Result<Stop>,
) -> (Stop, String) {
    let init = tos::program("init").unwrap();
    let mut fs = Fs::new(1000, 100);
    fs.add_device("/dev/console", 1).unwrap();
    fs.add_device("/dev/screen", 2).unwrap();
    fs.add_device("/dev/pointer", 3).unwrap();
    fs.add_file("/bin/init", &init.to_octets()).unwrap();
    fs.add_file("/bin/sh", &program.to_octets()).unwrap();
    run_on(fs.image().unwrap(), epoch, typed, drive)
}

/// Runs as `run_typing` does, with `disk` as the system disk.
fn run_on(
    disk: Vec<u8>,
    epoch: i64,
    typed: &[u8],
    drive: impl FnOnce(&mut System<Typed, Vec<u8>>, &Typed) -> std::io::Result<Stop>,
) -> (Stop, String) {
    let input = Typed(Rc::default());
    input.type_in(typed);
    let disk = Cursor::new(disk);
    let firmware = tos::firmware().unwrap();
    let kernel = tos::kernel().unwrap_or_else(|e| panic!("{}", e.join("\n")));
    let config = Config { ram_size: RAM };
    let mut system =
        System::boot(config, &firmware, Some(&kernel), input.clone(), Vec::new()).expect("boots");
    system.attach_disk(Disk::new(Box::new(disk)).expect("a disk"));
    system.set_epoch(tisa::Word::new(epoch.into()).expect("a word"));
    let stop = drive(&mut system, &input).expect("no host I/O error");
    let output = String::from_utf8_lossy(&system.into_output()).into_owned();
    // The kernel's two lines of boot messages give sizes that depend on
    // the build.
    let rest = output.splitn(3, '\n').nth(2).unwrap_or("").to_owned();
    (stop, rest)
}

/// `rename`, `link`, `access` and `ftruncate` (ADR-0042), the environment
/// and the limits of `execve` (ADR-0041).
#[test]
fn files_and_the_environment() {
    let (stop, output) = run("files");
    assert_eq!(stop, Stop::Exit(0), "{output}");
    assert_eq!(
        output,
        "PATH=/bin HOME=/\n\
         X=1\n\
         X unset\n\
         setenv a=b: -1 Invalid argument\n\
         rename a b: 0 \n\
         access a: -1 No such file or directory\n\
         access b: 0 \n\
         rename c over b: 0 \n\
         b holds 6 octets\n\
         rename d into d/e: -1 Invalid argument\n\
         rename d to w/g: 0 \n\
         access g/e: 0 \n\
         chdir g/e/..: 0 \n\
         cwd /w/g\n\
         rename g/e to e: 0 \n\
         e/.. is /w: 1\n\
         rename b over dir e: -1 Is a directory\n\
         rename dir e over b: -1 Not a directory\n\
         rename g over non-empty full: -1 Directory not empty\n\
         rename e over empty g: 0 \n\
         rename missing: -1 No such file or directory\n\
         rename ..: -1 Invalid argument\n\
         link b l: 0 \n\
         links of b: 2\n\
         link again: -1 File exists\n\
         link dir: -1 Operation not permitted\n\
         rename b over its link: 0 \n\
         unlink l: 0 \n\
         links of b: 1\n\
         ftruncate 2: 0 \n\
         size 2\n\
         ftruncate 4: 0 \n\
         read 4: 103 97 0 0\n\
         truncate 0: 0 \n\
         size 0\n\
         ftruncate read-only: -1 Invalid argument\n\
         ftruncate -1: -1 Invalid argument\n\
         execve 17 arguments: -1 Argument list too long\n\
         execve 299 octets: -1 Argument list too long\n"
    );
}

/// The clocks, sleeping and calendar time, and the times of files
/// (ADR-0044).
#[test]
fn clocks_and_times() {
    let (stop, output) = run_at("time", 1_765_324_800);
    assert_eq!(stop, Stop::Exit(0), "{output}");
    assert_eq!(
        output,
        "0: Thu Jan  1 00:00:00 UTC 1970|1970-01-01 00:00:00|001|0|01/01/70\n\
         -1: Wed Dec 31 23:59:59 UTC 1969|1969-12-31 23:59:59|365|-1|12/31/69\n\
         951782400: Tue Feb 29 00:00:00 UTC 2000|2000-02-29 00:00:00|060|951782400|02/29/00\n\
         1765324800: Wed Dec 10 00:00:00 UTC 2025|2025-12-10 00:00:00|344|1765324800|12/10/25\n\
         4102444799: Thu Dec 31 23:59:59 UTC 2099|2099-12-31 23:59:59|365|4102444799|12/31/99\n\
         timegm: 1\n\
         now is today: 1\n\
         nanoseconds in range: 1\n\
         bad clock: -1 Invalid argument\n\
         nanosleep: 0, slept a quarter: 1\n\
         sleep: 0\n\
         slept a second: 1\n\
         bad nanosleep: -1 Invalid argument\n\
         new file is from today: 1\n\
         utimensat: 0\n\
         mtime: 951782400\n\
         omitted: 951782400\n\
         touched today: 1\n\
         missing: -1 No such file or directory\n\
         console from 1970: 0\n"
    );
}

/// Handlers, masks, alarms, interrupted calls, `SIGPIPE`, process groups
/// and the console's foreground group (ADR-0045).
#[test]
fn signals_and_groups() {
    let (stop, output) = run("signals");
    assert_eq!(stop, Stop::Exit(0), "{output}");
    assert_eq!(
        output,
        "handled: 10, count 1\n\
         blocked: count 1\n\
         unblocked: count 2\n\
         ignored: alive\n\
         SIGKILL cannot be caught: 1 Invalid argument\n\
         alarm: 14\n\
         read interrupted: -1 Interrupted system call, by 14\n\
         broken pipe: -1 Broken pipe, signal 13\n\
         terminated: signal 15\n\
         ignoring TERM: exit 3\n\
         group of me: 1\n\
         same group: 1\n\
         group a: signal 15\n\
         group b: signal 15\n\
         no such group: -1 No such process\n\
         setpgid of a stranger: -1 No such process\n\
         foreground: 0\n\
         set foreground: 0, now 1\n"
    );
}

/// Runs `system` until its output contains `text`; returns how it
/// stopped if it stopped first.
fn run_until(system: &mut System<Typed, Vec<u8>>, text: &str) -> std::io::Result<Option<Stop>> {
    loop {
        let stop = system.run(Some(system.steps() + 100_000))?;
        if stop != Stop::StepLimit || system.steps() >= LIMIT {
            return Ok(Some(stop));
        }
        if String::from_utf8_lossy(system.board().console.output().as_slice()).contains(text) {
            return Ok(None);
        }
    }
}

/// The window size of the console and `SIGWINCH` (ADR-0046): the host's
/// terminal is 30 by 100, then 40 by 120 once the program is ready.
#[test]
fn the_window_size() {
    let (stop, output) = run_with("terminal", 0, |system| {
        system.window_size().set(30, 100);
        loop {
            let stop = system.run(Some(system.steps() + 100_000))?;
            if stop != Stop::StepLimit || system.steps() >= LIMIT {
                return Ok(stop);
            }
            if String::from_utf8_lossy(system.board().console.output().as_slice()).contains("ready")
            {
                break;
            }
        }
        system.window_size().set(40, 120);
        system.run(Some(LIMIT))
    });
    assert_eq!(stop, Stop::Exit(0), "{output}");
    assert_eq!(
        output,
        "host: 0 30x100 0 0, 0 SIGWINCH\n\
         set: 0\n\
         set: 0 10x40 0 0, 1 SIGWINCH\n\
         set again: 0\n\
         same: 0 10x40 0 0, 1 SIGWINCH\n\
         ready\n\
         resized: 0 40x120 0 0, 2 SIGWINCH\n\
         bad request: -1\n"
    );
}

/// The screen, the pointer and `poll` (ADR-0055): the program draws, then
/// waits for the mouse, which moves and presses its left button.
#[test]
fn the_screen_and_the_pointer() {
    use tvm::screen::{PointerEvent, pixel};
    let mut picture = None;
    let mut after = None;
    let (stop, output) = run_with("screen", 0, |system| {
        if let Some(stop) = run_until(system, "ready")? {
            return Ok(stop);
        }
        picture = Some(system.picture());
        system.push_pointer(PointerEvent::Move { x: 5, y: 6 });
        system.push_pointer(PointerEvent::Press {
            x: 5,
            y: 6,
            button: 1,
        });
        let stop = system.run(Some(LIMIT));
        after = Some(system.picture());
        stop
    });
    assert_eq!(stop, Stop::Exit(0), "{output}");
    assert_eq!(
        output,
        "size: 0 1024x768\n\
         draw: 138 of 138\n\
         bad weight: -1 Invalid argument\n\
         bad command: -1 Invalid argument\n\
         cursor: 0\n\
         nothing yet: 0 0 0\n\
         ready\n\
         pointer: 1 0 1\n\
         event 1 at 5,6 button 0 buttons 0\n\
         event 2 at 5,6 button 1 buttons 1\n"
    );
    let picture = picture.expect("the program got ready");
    let at = |x: i64, y: i64| i64::from(picture.pixels[(y * WIDTH_PIXELS + x) as usize].value());
    let (black, white) = (pixel(-13, -13, -13), pixel(13, 13, 13));
    assert_eq!(
        [at(9, 20), at(10, 20), at(12, 21), at(13, 21)],
        [black, white, white, black]
    );
    // The glyph: red, green, and the black it leaves.
    assert_eq!(
        [at(0, 0), at(1, 0), at(2, 0)],
        [pixel(13, -13, -13), pixel(-13, 13, -13), black]
    );
    // The image, and its copy.
    assert_eq!(
        [at(100, 100), at(101, 100), at(100, 101), at(101, 101)],
        [1, 2, 3, 4]
    );
    assert_eq!([at(200, 200), at(201, 201)], [1, 4]);
    // White over black at a weight of 9: (9 × 13 − 18 × 13) / 27 = −4.33…, so −4.
    assert_eq!(at(300, 300), pixel(-4, -4, -4));
    let cursor = picture.cursor.expect("a cursor");
    assert_eq!((cursor.x, cursor.y, cursor.mask[0]), (-1, -1, 1));
    // The kernel moves the cursor's hot spot, (1, 1), to the pointer.
    let cursor = after.and_then(|p| p.cursor).expect("a cursor");
    assert_eq!((cursor.x, cursor.y), (4, 5));
}

/// `SCREEN_CLIP` (ADR-0058) cuts every command at the edges of its
/// rectangle, lists may take many pages, and a wrong command ends one.
#[test]
fn the_screen_clips() {
    let mut picture = None;
    let (stop, output) = run_with("clip", 0, |system| {
        let stop = system.run(Some(LIMIT));
        picture = Some(system.picture());
        stop
    });
    assert_eq!(stop, Stop::Exit(0), "{output}");
    assert_eq!(
        output,
        "clips: 1\n\
         long: 1\n\
         images: 1\n\
         bad color: -1 Invalid argument\n\
         cut short: -1 Invalid argument\n\
         not a word: -1 Invalid argument\n\
         not mapped: -1 Bad address\n"
    );
    let picture = picture.expect("the program ran");
    let at = |x: i64, y: i64| picture.pixels[(y * WIDTH_PIXELS + x) as usize].value();
    let mut colors = std::collections::BTreeSet::new();
    for y in -10..30 {
        for x in -10..30 {
            let inside = (0..20).contains(&x) && (0..20).contains(&y);
            let whole = at(100 + x, 100 + y);
            assert_eq!(at(200 + x, 100 + y), if inside { whole } else { 0 });
            assert_eq!(at(300 + x, 100 + y), 0);
            if x >= 10 && y >= 10 {
                // The square at (−10, −10) of the screen.
                let shown = if inside { whole } else { 0 };
                assert_eq!(at(x - 10, y - 10), shown, "{x} {y}");
            }
            colors.insert(whole);
        }
    }
    assert!(colors.len() > 50, "every command drew");
    for i in 0..400 {
        assert_eq!(i64::from(at(i % 40 * 2, 200 + i / 40 * 2)), i + 1);
    }
    for i in 0..30 {
        for p in [0, 37, 99] {
            let (x, y) = (i * 12 + p % 10, 300 + p / 10);
            assert_eq!(i64::from(at(x, y)), p * 190 - 9000);
        }
    }
    assert_eq!((at(0, 350), at(1, 350)), (77, 0));
}

/// What drawing costs, for ADR-0055 and ADR-0058.
#[test]
#[ignore = "a tool: prints what drawing costs"]
fn the_cost_of_drawing() {
    eprintln!("{}", run("cost").1);
}

/// `paint` (ADR-0055): a click picks blue from the palette, a drag draws a
/// rectangle with its shadow, the wheel makes the next one less opaque,
/// and q quits.
#[test]
fn paint_draws_with_the_mouse() {
    use tvm::screen::{PointerEvent, pixel};
    let paint = tos::program("paint").unwrap_or_else(|e| panic!("{}", e.join("\n")));
    let mut seen = None;
    let mut after = None;
    let (stop, output) = run_program(&paint, 0, b"", |system, input| {
        let at = |s: &System<Typed, Vec<u8>>, x: i64, y: i64| {
            i64::from(s.picture().pixels[(y * WIDTH_PIXELS + x) as usize].value())
        };
        // The palette's background shows once paint has drawn.
        while at(system, 5, 758) != pixel(6, 6, 6) {
            let stop = system.run(Some(system.steps() + 100_000))?;
            if stop != Stop::StepLimit || system.steps() >= LIMIT {
                return Ok(stop);
            }
        }
        let events = [
            // Swatch 2, −11 = 0tTT1 in trits: blue.
            PointerEvent::Press {
                x: 12 + 2 * 23 + 5,
                y: 738,
                button: 1,
            },
            PointerEvent::Release {
                x: 12 + 2 * 23 + 5,
                y: 738,
                button: 1,
            },
            PointerEvent::Press {
                x: 100,
                y: 100,
                button: 1,
            },
            PointerEvent::Move { x: 150, y: 120 },
            PointerEvent::Release {
                x: 199,
                y: 149,
                button: 1,
            },
            PointerEvent::Wheel {
                x: 300,
                y: 300,
                direction: -1,
            },
        ];
        for e in events {
            system.push_pointer(e);
            system.run(Some(system.steps() + 2_000_000))?;
        }
        seen = Some(system.picture());
        input.type_in(b"q");
        let stop = system.run(Some(LIMIT));
        after = Some(system.picture());
        stop
    });
    assert_eq!(stop, Stop::Exit(0), "{output}");
    let picture = seen.expect("paint drew");
    let at = |x: i64, y: i64| i64::from(picture.pixels[(y * WIDTH_PIXELS + x) as usize].value());
    let blue = pixel(-13, -13, 13);
    // The rectangle, its shadow where the rectangle is not, and the canvas:
    // black at a weight of 9 over white is (9 × −13 + 18 × 13) / 27 = 4.33…,
    // so 4.
    assert_eq!([at(100, 100), at(199, 149)], [blue, blue]);
    assert_eq!(
        [at(202, 152), at(104, 152)],
        [pixel(4, 4, 4), pixel(13, 13, 13)]
    );
    // The title's T, in the blue of Ant Design, and its shadow, the
    // glyph's −1 trits.
    assert_eq!(
        [at(13, 9), at(15, 11)],
        [pixel(-11, -1, 13), pixel(4, 4, 6)]
    );
    // The wheel took the weight from 27 to 24: the ninth block is gray.
    assert_eq!(
        [at(445, 20), at(605, 20)],
        [pixel(-11, -1, 13), pixel(8, 8, 8)]
    );
    // The cursor's hot spot, its corner, followed the pointer.
    let cursor = picture.cursor.expect("a cursor");
    assert_eq!((cursor.x, cursor.y, cursor.mask[0]), (300, 300, -1));
    // Quitting leaves the screen gray, without a cursor.
    let after = after.expect("paint quit");
    assert_eq!(
        (i64::from(after.pixels[0].value()), after.cursor),
        (0, None)
    );
}

/// Runs `system` until it waits for input, which takes it some time with
/// nothing to do, and returns the instructions it took to get there.
fn settle(system: &mut System<Typed, Vec<u8>>) -> std::io::Result<u64> {
    const QUIET: u64 = 1_000_000;
    let start = system.steps();
    let mut last = (system.picture(), start);
    while system.steps() < last.1 + QUIET {
        if system.run(Some(system.steps() + 20_000))? != Stop::StepLimit {
            break;
        }
        let picture = system.picture();
        if picture != last.0 {
            last = (picture, system.steps());
        }
    }
    Ok(last.1 - start)
}

/// Runs `system` until its picture is not `before`, then settles: for what
/// takes longer to start drawing than `settle` waits.
fn settle_changed(
    system: &mut System<Typed, Vec<u8>>,
    before: &tvm::screen::Picture,
) -> std::io::Result<u64> {
    let start = system.steps();
    while system.picture() == *before {
        assert!(system.steps() < start + LIMIT, "the picture stays the same");
        if system.run(Some(system.steps() + 20_000))? != Stop::StepLimit {
            break;
        }
    }
    settle(system)?;
    Ok(system.steps() - start)
}

/// Types `keys`, and settles.
fn settle_after(
    system: &mut System<Typed, Vec<u8>>,
    input: &Typed,
    keys: &[u8],
) -> std::io::Result<u64> {
    input.type_in(keys);
    settle(system)
}

/// Writes a picture as a PPM file to `$TOS_PICTURES/NAME.ppm`, to look at.
fn keep(name: &str, picture: &tvm::screen::Picture) {
    let Some(dir) = std::env::var_os("TOS_PICTURES") else {
        return;
    };
    let mut out = format!("P6 {} {} 255\n", picture.width, picture.height).into_bytes();
    for p in picture.to_rgb() {
        out.extend(&p.to_be_bytes()[1..]);
    }
    std::fs::write(Path::new(&dir).join(format!("{name}.ppm")), out).expect("the directory exists");
}

/// The controls of the kit in pixels (ADR-0058). What a key changes is
/// painted alone, and must leave what painting everything leaves.
#[test]
fn the_canvas_paints_only_what_changed() {
    use tvm::screen::pixel;
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/objc/canvas.to");
    let program = tos::objc_program(&path).unwrap_or_else(|e| panic!("{}", e.join("\n")));
    let (stop, output) = run_program(&program, 0, b"", |system, input| {
        while system.picture().pixels[0] != tisa::Tryte::MAX {
            let stop = system.run(Some(system.steps() + 100_000))?;
            if stop != Stop::StepLimit || system.steps() >= LIMIT {
                return Ok(stop);
            }
        }
        settle(system)?;
        let picture = system.picture();
        keep("gallery", &picture);
        let at =
            |x: i64, y: i64| i64::from(picture.pixels[(y * WIDTH_PIXELS + x) as usize].value());
        let (pale, blue) = (pixel(12, 12, 12), pixel(-11, -1, 13));
        // The bar of the key window's title, the outline of the field that
        // gets the keys, and the list's selected line.
        assert_eq!([at(70, 50), at(140, 80), at(200, 160)], [pale, blue, pale]);
        let keys = [
            "A",
            "d",
            "a",
            "\x1b[D",
            "X",
            "\x7f",
            "a longer name than fits",
            "\t",
            " ",
            "\t",
            "\x1b[B",
            "\x1b[B",
            "\x1b[6~",
            "\t",
            "\x1b[B",
            "\x1b[6~",
            "\x1b[F",
            "\t",
            "\r",
            "e",
            "\t",
            "\x1b[C",
            "\r",
        ];
        for (i, key) in keys.into_iter().enumerate() {
            input.type_in(key.as_bytes());
            let took = settle(system)?;
            let alone = system.picture();
            keep(&format!("gallery-{i}"), &alone);
            input.type_in(b"\x12");
            let all = settle(system)?;
            assert!(system.picture() == alone, "after {key:?}");
            eprintln!("{key:?}: {took} instructions, all: {all}");
        }
        input.type_in(b"q");
        system.run(Some(system.steps() + LIMIT))
    });
    assert_eq!(stop, Stop::Exit(0), "{output}");
}

/// Windows in pixels (ADR-0058): a click brings one to the front, its title
/// drags it, also partly off the screen, and its box closes it. After each
/// event the picture is the one that painting everything leaves.
#[test]
fn windows_move_overlap_and_close() {
    use tvm::screen::{PointerEvent, pixel};
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/objc/canvas.to");
    let program = tos::objc_program(&path).unwrap_or_else(|e| panic!("{}", e.join("\n")));
    let (stop, output) = run_program(&program, 0, b"", |system, input| {
        while system.picture().pixels[0] != tisa::Tryte::MAX {
            let stop = system.run(Some(system.steps() + 100_000))?;
            if stop != Stop::StepLimit || system.steps() >= LIMIT {
                return Ok(stop);
            }
        }
        settle(system)?;
        let at = |s: &System<Typed, Vec<u8>>, x: i64, y: i64| {
            i64::from(s.picture().pixels[(y * WIDTH_PIXELS + x) as usize].value())
        };
        let press = |x, y| PointerEvent::Press { x, y, button: 1 };
        let release = |x, y| PointerEvent::Release { x, y, button: 1 };
        let drag = |x, y| PointerEvent::Move { x, y };
        let (pale, white) = (pixel(12, 12, 12), pixel(13, 13, 13));
        // A pixel of the title bar of the window "Under", at (400, 300), and
        // of the gallery's, at (60, 40).
        assert_eq!([at(system, 590, 305), at(system, 70, 45)], [white, pale]);
        let events = [
            ("front", press(550, 310)),
            ("down", release(550, 310)),
            ("drag", press(550, 310)),
            ("drag", drag(540, 305)),
            ("drag", drag(450, 250)),
            ("drag", drag(300, 120)),
            ("off the left", drag(5, 60)),
            ("off the bottom", drag(400, 767)),
            ("back", drag(560, 420)),
            ("dropped", release(560, 420)),
            ("not held", drag(100, 400)),
            ("gallery", press(70, 45)),
            ("gallery", drag(90, 65)),
            ("gallery", release(90, 65)),
            ("under", press(560, 425)),
            ("under", release(560, 425)),
        ];
        for (i, (what, event)) in events.into_iter().enumerate() {
            system.push_pointer(event);
            let took = settle(system)?;
            let alone = system.picture();
            keep(&format!("windows-{i:02}"), &alone);
            input.type_in(b"\x12");
            let all = settle(system)?;
            assert!(
                system.picture().pixels == alone.pixels,
                "after {i}, {what}, {event:?}"
            );
            eprintln!("{what} {event:?}: {took} instructions, all: {all}");
        }
        // Forty moves at once are drawn as a few.
        system.push_pointer(press(90, 65));
        for i in 0..40 {
            system.push_pointer(drag(90 + i, 65 + i / 2));
        }
        system.push_pointer(release(129, 84));
        let took = settle(system)?;
        eprintln!("40 moves: {took} instructions");
        assert!(took < 3_000_000, "{took}");
        assert_eq!([at(system, 125, 84), at(system, 82, 62)], [pale, white]);
        // The box in the corner of "Under", at (586, 416), closes it when the
        // button goes up on it. A click on the title brings it to the front.
        for event in [press(560, 430), release(560, 430)] {
            system.push_pointer(event);
        }
        for event in [press(594, 424), drag(300, 300), release(300, 300)] {
            system.push_pointer(event);
        }
        settle(system)?;
        keep("windows-open", &system.picture());
        let before = system.picture();
        for event in [press(594, 424), release(594, 424)] {
            system.push_pointer(event);
        }
        settle(system)?;
        keep("windows-closed", &system.picture());
        assert_eq!(
            i64::from(before.pixels[425 * WIDTH_PIXELS as usize + 590].value()),
            pale
        );
        assert_eq!(at(system, 590, 425), white, "the window closed");
        // The field has the keys, and passes Ctrl-C on.
        input.type_in(b"\x03");
        system.run(Some(system.steps() + LIMIT))
    });
    assert_eq!(stop, Stop::Exit(0), "{output}");
}

/// The table, the tabs and the choice from a list in pixels (ADR-0059). After
/// each event the picture is the one that painting everything leaves.
#[test]
fn the_gallery_paints_only_what_changed() {
    use tvm::screen::{PointerEvent, pixel};
    enum Do {
        Key(&'static str),
        Click(i64, i64),
        Wheel(i64, i64),
    }
    use Do::{Click, Key, Wheel};
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/objc/gallery.to");
    let program = tos::objc_program(&path).unwrap_or_else(|e| panic!("{}", e.join("\n")));
    let (stop, output) = run_program(&program, 0, b"", |system, input| {
        while system.picture().pixels[0] != tisa::Tryte::MAX {
            let stop = system.run(Some(system.steps() + 100_000))?;
            if stop != Stop::StepLimit || system.steps() >= LIMIT {
                return Ok(stop);
            }
        }
        settle(system)?;
        let white = pixel(13, 13, 13);
        let chosen = pixel(10, 12, 13);
        // What to do, and a pixel to look at after it, with its color.
        let steps = [
            // The window in front is low: the choice opens over its control.
            ("fields", Key("\x1b[C"), None),
            ("name", Key("\tx"), None),
            ("the choice", Key("\t"), None),
            ("open", Key("\r"), Some((370, 676, chosen))),
            ("down", Key("\x1b[B"), Some((370, 694, chosen))),
            ("swallowed", Key("q"), Some((370, 694, chosen))),
            ("chosen", Key("\r"), Some((370, 694, white))),
            ("open by mouse", Click(250, 744), Some((370, 694, chosen))),
            ("outside", Click(250, 633), Some((370, 694, white))),
            ("open again", Click(250, 744), Some((370, 694, chosen))),
            ("last line", Click(250, 712), Some((370, 712, white))),
            // The other, with its table.
            ("in front", Click(250, 30), None),
            ("to the table", Key("\x1b[C\x1b[C"), None),
            ("its lines", Key("\t"), Some((200, 131, chosen))),
            ("a line", Key("\x1b[B"), Some((200, 149, chosen))),
            ("the last", Key("\x1b[F"), Some((200, 257, chosen))),
            ("the wheel", Wheel(200, 180), None),
            ("sorted", Click(260, 110), Some((200, 131, chosen))),
            ("turned around", Click(260, 110), Some((200, 131, chosen))),
            ("a line clicked", Click(200, 185), Some((200, 185, chosen))),
            ("buttons", Click(90, 64), None),
        ];
        for (i, (what, step, look)) in steps.into_iter().enumerate() {
            match step {
                Key(k) => input.type_in(k.as_bytes()),
                Click(x, y) => {
                    system.push_pointer(PointerEvent::Press { x, y, button: 1 });
                    system.push_pointer(PointerEvent::Release { x, y, button: 1 });
                }
                Wheel(x, y) => system.push_pointer(PointerEvent::Wheel {
                    x,
                    y,
                    direction: -1,
                }),
            }
            let took = settle(system)?;
            let alone = system.picture();
            keep(&format!("controls-{i:02}"), &alone);
            if let Some((x, y, color)) = look {
                let found = i64::from(alone.pixels[(y * WIDTH_PIXELS + x) as usize].value());
                assert_eq!(found, color, "{i}, {what}: at ({x}, {y})");
            }
            input.type_in(b"\x12");
            let all = settle(system)?;
            assert!(system.picture().pixels == alone.pixels, "after {i}, {what}");
            eprintln!("{what}: {took} instructions, all: {all}");
        }
        input.type_in(b"\x03");
        system.run(Some(system.steps() + LIMIT))
    });
    assert_eq!(stop, Stop::Exit(0), "{output}");
}

/// `desk` (ADR-0058): the browser and the calculator as windows, which the
/// mouse opens, drags, uses and closes.
#[test]
fn desk_shows_files_and_calc_in_windows() {
    use tvm::screen::{PointerEvent, pixel};
    let disk = tos::system_disk().unwrap_or_else(|e| panic!("{}", e.join("\n")));
    let (slate, white) = (pixel(-6, -2, 1), pixel(13, 13, 13));
    let (pale, chosen) = (pixel(12, 12, 12), pixel(10, 12, 13));
    let mut left = None;
    let (stop, output) = run_on(disk, 0, b"desk\n", |system, input| {
        let at = |s: &System<Typed, Vec<u8>>, x: i64, y: i64| {
            i64::from(s.picture().pixels[(y * WIDTH_PIXELS + x) as usize].value())
        };
        while at(system, 630, 470) != slate {
            let stop = system.run(Some(system.steps() + 100_000))?;
            if stop != Stop::StepLimit || system.steps() >= LIMIT {
                keep("desk-0", &system.picture());
                return Ok(stop);
            }
        }
        settle(system)?;
        let click = |system: &mut System<Typed, Vec<u8>>, x, y| {
            system.push_pointer(PointerEvent::Press { x, y, button: 1 });
            system.push_pointer(PointerEvent::Release { x, y, button: 1 });
        };
        keep("desk-0", &system.picture());
        // A click on what is behind the windows leaves them where they are.
        let before = system.picture().pixels.clone();
        click(system, 300, 300);
        settle(system)?;
        assert!(
            before == system.picture().pixels,
            "a click behind the windows changed the picture"
        );
        // Files: the table's first line is selected. Enter opens bin.
        click(system, 60, 60);
        settle(system)?;
        assert_eq!([at(system, 120, 30), at(system, 320, 98)], [pale, chosen]);
        input.type_in(b"\r");
        settle(system)?;
        // A click on a title sorts by it, and another turns the lines around;
        // the one selected stays so.
        let mut before = system.picture();
        for _ in 0..2 {
            // The cursor moves at once: what is waited for is the lines.
            system.push_pointer(PointerEvent::Move { x: 260, y: 78 });
            settle(system)?;
            before = system.picture();
            click(system, 260, 78);
            settle_changed(system, &before)?;
        }
        assert!(before != system.picture(), "the lines turned around");
        keep("desk-1", &system.picture());
        // The calculator opens over it, and is dragged away.
        click(system, 60, 98);
        settle(system)?;
        let typed = settle_after(system, input, b"12*(3+0t1T)\r")?;
        eprintln!("an expression: {typed} instructions");
        keep("desk-2", &system.picture());
        let title = |x, y| PointerEvent::Move { x, y };
        system.push_pointer(PointerEvent::Press {
            x: 400,
            y: 95,
            button: 1,
        });
        for i in 1..=5 {
            system.push_pointer(title(400 - 4 * i, 95 + 10 * i));
            settle(system)?;
        }
        system.push_pointer(PointerEvent::Release {
            x: 380,
            y: 145,
            button: 1,
        });
        settle(system)?;
        keep("desk-3", &system.picture());
        // q closes it, and a click brings Files to the front: up to the
        // root, to etc, and the file there.
        settle_after(system, input, b"q")?;
        click(system, 400, 30);
        settle(system)?;
        settle_after(system, input, b"\x1b[H\r")?;
        settle_after(system, input, b"\x1b[B\x1b[B\r")?;
        settle_after(system, input, b"\x1b[F\r")?;
        keep("desk-4", &system.picture());
        settle_after(system, input, b"q")?;
        keep("desk-5", &system.picture());
        settle_after(system, input, b"q")?;
        assert_eq!([at(system, 300, 200), at(system, 25, 20)], [slate, pale]);
        assert_eq!(at(system, 100, 150), white);
        // The gallery of controls.
        click(system, 60, 124);
        settle(system)?;
        keep("desk-6", &system.picture());
        assert_ne!(at(system, 300, 200), slate);
        settle_after(system, input, b"q")?;
        assert_eq!(at(system, 300, 200), slate);
        // Quit, and the shell has the terminal again.
        click(system, 60, 156);
        settle(system)?;
        left = Some(at(system, 300, 200));
        input.type_in(b"echo back\nexit\n");
        system.run(Some(system.steps() + LIMIT))
    });
    assert_eq!(stop, Stop::Exit(0), "{output}");
    assert_eq!(left, Some(0), "the screen is left gray");
    assert!(output.ends_with("echo back\nback\n/ $ exit\n"), "{output}");
}

/// The line discipline and `termios` (ADR-0047).
#[test]
fn the_line_discipline() {
    let typed = b"hex\x7fllo\nsecret\n\x04";
    let (stop, output) = run_typing("termios", 0, typed, |system, input| {
        if let Some(stop) = run_until(system, "raw mode")? {
            return Ok(stop);
        }
        input.type_in(b"ab\x03c\r");
        system.run(Some(LIMIT))
    });
    assert_eq!(stop, Stop::Exit(0), "{output}");
    assert_eq!(
        output,
        "tcgetattr: 0\n\
         flags: 2400 5 277 100073\n\
         cc: 3 28 127 21 4 0 1\n\
         isatty: 1 0\n\
         hello\n\
         canonical: 6 104 101 108 108 111 10\n\
         no echo: 7 115 101 99 114 101 116 10\n\
         end of file: 0\n\
         raw mode\n\
         raw: 5 97 98 3 99 13\n\
         nothing waiting: 0\n\
         timed out: 0\n\
         waited 300 ms: 1\n\
         tcflush: 0\n\
         bad when: -1\n\
         restored: 1\n"
    );
}
