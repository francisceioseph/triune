//! The devices of the full platform (spec §9.8): a console, a timer and a
//! power controller.
//!
//! Each device answers word reads and writes at offsets from its base.
//! Reads have no side effect; only writes change a device. The console keeps
//! the host streams and remembers the first host I/O error, which the
//! platform reports after the instruction that caused it.

use core::cell::RefCell;
use std::io::{self, Read, Write};

use tisa::Word;

/// A small integer as a word.
fn small(v: i64) -> Word {
    Word::new(v.into()).expect("a small integer fits a word")
}

/// The largest word: the value of `TIMECMP` at reset (spec §9.8).
pub const TIMECMP_RESET: Word = Word::MAX;

/// A device register's offset from its device's base.
pub type Offset = i64;

/// The console: `TX` at offset 0, `RX` at offset 3 (spec §9.8).
#[derive(Debug)]
pub struct Console<R, W> {
    input: RefCell<Input<R>>,
    output: RefCell<W>,
    error: Option<io::Error>,
}

/// The input stream and the octet `RX` shows, read only when first needed.
#[derive(Debug)]
struct Input<R> {
    reader: R,
    /// The next octet, or −1 at end of input, once it has been read.
    next: Option<i16>,
    error: Option<io::Error>,
}

impl<R: Read> Input<R> {
    /// The octet `RX` shows: the next input octet, or −1 at the end. A host
    /// read error counts as the end of input and is kept for the platform.
    fn peek(&mut self) -> i16 {
        if let Some(octet) = self.next {
            return octet;
        }
        let mut byte = [0_u8];
        let octet = loop {
            match self.reader.read(&mut byte) {
                Ok(0) => break -1,
                Ok(_) => break i16::from(byte[0]),
                Err(e) if e.kind() == io::ErrorKind::Interrupted => {}
                Err(e) => {
                    self.error.get_or_insert(e);
                    break -1;
                }
            }
        };
        self.next = Some(octet);
        octet
    }
}

/// The offset of `TX`.
pub const TX: Offset = 0;
/// The offset of `RX`.
pub const RX: Offset = 3;

impl<R: Read, W: Write> Console<R, W> {
    /// A console that reads `input` and writes `output`.
    pub const fn new(input: R, output: W) -> Self {
        Self {
            input: RefCell::new(Input {
                reader: input,
                next: None,
                error: None,
            }),
            output: RefCell::new(output),
            error: None,
        }
    }

    /// Whether `offset` is a register.
    #[must_use]
    pub const fn has(offset: Offset) -> bool {
        matches!(offset, TX | RX)
    }

    /// Reads a register.
    pub fn read(&self, offset: Offset) -> Word {
        match offset {
            RX => {
                // What was written so far should reach the user before the
                // program waits for input. A flush error shows on the next write.
                let _ = self.output.borrow_mut().flush();
                small(self.input.borrow_mut().peek().into())
            }
            _ => Word::ZERO,
        }
    }

    /// Writes a register.
    pub fn write(&mut self, offset: Offset, value: Word) {
        match offset {
            TX => {
                if let Ok(octet) = u8::try_from(value.value()) {
                    let output = self.output.get_mut();
                    let result = output.write_all(&[octet]).and_then(|()| {
                        if octet == b'\n' {
                            output.flush()
                        } else {
                            Ok(())
                        }
                    });
                    if let Err(e) = result {
                        self.error.get_or_insert(e);
                    }
                }
            }
            RX => {
                let input = self.input.get_mut();
                input.peek();
                input.next = None;
            }
            _ => {}
        }
    }

    /// Flushes the output.
    ///
    /// # Errors
    ///
    /// Returns the host's error.
    pub fn flush(&mut self) -> io::Result<()> {
        self.output.get_mut().flush()
    }

    /// Takes the first host I/O error since the last call, if any.
    pub fn take_error(&mut self) -> Option<io::Error> {
        self.error
            .take()
            .or_else(|| self.input.get_mut().error.take())
    }

    /// The output stream.
    pub fn output(&self) -> core::cell::Ref<'_, W> {
        self.output.borrow()
    }

    /// Consumes the console and returns its output stream.
    pub fn into_output(self) -> W {
        self.output.into_inner()
    }
}

/// The timer: `TIME` at offset 0, `TIMECMP` at offset 3 (spec §9.8).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Timer {
    time: Word,
    timecmp: Word,
}

/// The offset of `TIME`.
pub const TIME: Offset = 0;
/// The offset of `TIMECMP`.
pub const TIMECMP: Offset = 3;

impl Timer {
    /// The timer at reset: `TIME` = 0, `TIMECMP` = the largest word.
    #[must_use]
    pub const fn new() -> Self {
        Self {
            time: Word::ZERO,
            timecmp: TIMECMP_RESET,
        }
    }

    /// Whether `offset` is a register.
    #[must_use]
    pub const fn has(offset: Offset) -> bool {
        matches!(offset, TIME | TIMECMP)
    }

    /// Reads a register.
    #[must_use]
    pub const fn read(&self, offset: Offset) -> Word {
        match offset {
            TIME => self.time,
            TIMECMP => self.timecmp,
            _ => Word::ZERO,
        }
    }

    /// Writes a register. `TIME` ignores writes.
    pub const fn write(&mut self, offset: Offset, value: Word) {
        if offset == TIMECMP {
            self.timecmp = value;
        }
    }

    /// Advances `TIME` by one tick.
    pub const fn tick(&mut self) {
        self.time = self.time.wrapping_add(1);
    }

    /// Whether the M timer interrupt is pending: `TIME` ≥ `TIMECMP`.
    #[must_use]
    pub fn pending(&self) -> bool {
        self.time >= self.timecmp
    }
}

impl Default for Timer {
    fn default() -> Self {
        Self::new()
    }
}

/// The power controller: `EXIT` at offset 0 (spec §9.8).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Power {
    exit: Option<u8>,
}

/// The offset of `EXIT`.
pub const EXIT: Offset = 0;

impl Power {
    /// Whether `offset` is a register.
    #[must_use]
    pub const fn has(offset: Offset) -> bool {
        offset == EXIT
    }

    /// Writes a register: `EXIT` asks the machine to stop with status
    /// wrapU(value, 8).
    pub fn write(&mut self, offset: Offset, value: Word) {
        if offset == EXIT {
            self.exit = Some(value.value().rem_euclid(256) as u8);
        }
    }

    /// The status the machine must stop with, once `EXIT` has been written.
    #[must_use]
    pub const fn exit(&self) -> Option<u8> {
        self.exit
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn w(v: i64) -> Word {
        small(v)
    }

    #[test]
    fn console_reads_do_not_consume() {
        let mut c = Console::new(&b"hi"[..], Vec::new());
        assert_eq!(c.read(RX), w(i64::from(b'h')));
        assert_eq!(c.read(RX), w(i64::from(b'h')));
        c.write(RX, Word::ZERO);
        assert_eq!(c.read(RX), w(i64::from(b'i')));
        c.write(RX, Word::ZERO);
        assert_eq!(c.read(RX), w(-1));
        c.write(RX, Word::ZERO);
        assert_eq!(c.read(RX), w(-1));
    }

    #[test]
    fn console_sends_only_octets() {
        let mut c = Console::new(&b""[..], Vec::new());
        for v in [72, 256, -1, 105] {
            c.write(TX, w(v));
        }
        assert_eq!(*c.output(), b"Hi");
        assert_eq!(c.read(TX), Word::ZERO);
    }

    #[test]
    fn timer_compares() {
        let mut t = Timer::new();
        assert!(!t.pending());
        t.write(TIMECMP, w(2));
        t.write(TIME, w(100));
        t.tick();
        assert!(!t.pending());
        t.tick();
        assert!(t.pending());
        assert_eq!(t.read(TIME), w(2));
    }

    #[test]
    fn power_wraps_the_status() {
        let mut p = Power::default();
        assert_eq!(p.exit(), None);
        p.write(EXIT, w(-1));
        assert_eq!(p.exit(), Some(255));
    }
}
