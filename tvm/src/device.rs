//! The devices of the full platform (spec §9.8): a console, a timer, a
//! power controller, an interrupt controller and a disk.
//!
//! Each device answers word reads and writes at offsets from its base.
//! Reads have no side effect; only writes change a device. The console and
//! the disk keep host streams and remember the first host I/O error, which
//! the platform reports after the instruction that caused it.

use core::cell::{Cell, RefCell};
use std::collections::VecDeque;
use std::io::{self, Read, Seek, SeekFrom, Write};
use std::sync::Arc;
use std::sync::atomic::{AtomicU16, Ordering};
use std::sync::mpsc::{self, Receiver, Sender, TryRecvError};
use std::thread;

use tisa::{Trit, Tryte, Word};

/// A small integer as a word.
fn small(v: i64) -> Word {
    Word::new(v.into()).expect("a small integer fits a word")
}

/// The largest word: the value of `TIMECMP` at reset (spec §9.8).
pub const TIMECMP_RESET: Word = Word::MAX;

/// A device register's offset from its device's base.
pub type Offset = i64;

/// What the console's input has to offer.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Arrival {
    /// The next octet.
    Octet(u8),
    /// Input has ended.
    End,
    /// Nothing has arrived yet.
    NotYet,
}

/// The host side of the console's input.
pub trait Input {
    /// The next octet, or the end of input. With `wait`, waits for one;
    /// without, returns [`Arrival::NotYet`] if nothing has arrived.
    ///
    /// # Errors
    ///
    /// Returns the host's read error.
    fn next(&mut self, wait: bool) -> io::Result<Arrival>;

    /// Whether input arrives at a moment the host chooses, so that a run
    /// does not repeat anyway. The platform then looks for new input only
    /// every few hundred instructions, instead of before each one.
    fn is_asynchronous(&self) -> bool {
        false
    }
}

/// Any reader is an input whose octets have always arrived: reading it may
/// wait, so it never answers [`Arrival::NotYet`]. A byte string as input
/// makes every run repeat exactly.
impl<R: Read> Input for R {
    fn next(&mut self, _wait: bool) -> io::Result<Arrival> {
        let mut byte = [0_u8];
        loop {
            match self.read(&mut byte) {
                Ok(0) => return Ok(Arrival::End),
                Ok(_) => return Ok(Arrival::Octet(byte[0])),
                Err(e) if e.kind() == io::ErrorKind::Interrupted => {}
                Err(e) => return Err(e),
            }
        }
    }
}

/// Input read by a host thread, so that the machine runs on while nothing
/// has arrived: what TVM uses for its standard input (ADR-0026).
#[derive(Debug)]
pub struct HostInput {
    chunks: Receiver<io::Result<Vec<u8>>>,
    buffer: VecDeque<u8>,
    ended: bool,
}

impl HostInput {
    /// Starts a thread that reads `reader` until it ends.
    pub fn spawn(reader: impl Read + Send + 'static) -> Self {
        let (sender, input) = Self::channel();
        Self::feed(reader, sender);
        input
    }

    /// Input from the chunks of octets that other threads send. An empty
    /// chunk, or the last sender gone, ends it. A window sends its keys
    /// here beside a terminal's (ADR-0055).
    #[must_use]
    pub fn channel() -> (Sender<io::Result<Vec<u8>>>, Self) {
        let (sender, chunks) = mpsc::channel();
        let input = Self {
            chunks,
            buffer: VecDeque::new(),
            ended: false,
        };
        (sender, input)
    }

    /// Starts a thread that reads `reader` until it ends, and sends what it
    /// reads to `sender`.
    pub fn feed(mut reader: impl Read + Send + 'static, sender: Sender<io::Result<Vec<u8>>>) {
        thread::spawn(move || {
            let mut buf = [0_u8; 4096];
            loop {
                let chunk = match reader.read(&mut buf) {
                    Ok(n) => Ok(buf[..n].to_vec()),
                    Err(e) if e.kind() == io::ErrorKind::Interrupted => continue,
                    Err(e) => Err(e),
                };
                let last = !matches!(&chunk, Ok(c) if !c.is_empty());
                if sender.send(chunk).is_err() || last {
                    break;
                }
            }
        });
    }
}

impl Input for HostInput {
    fn is_asynchronous(&self) -> bool {
        true
    }

    fn next(&mut self, wait: bool) -> io::Result<Arrival> {
        loop {
            if let Some(octet) = self.buffer.pop_front() {
                return Ok(Arrival::Octet(octet));
            }
            if self.ended {
                return Ok(Arrival::End);
            }
            let chunk = if wait {
                self.chunks.recv().ok()
            } else {
                match self.chunks.try_recv() {
                    Ok(chunk) => Some(chunk),
                    Err(TryRecvError::Empty) => return Ok(Arrival::NotYet),
                    Err(TryRecvError::Disconnected) => None,
                }
            };
            match chunk {
                Some(Ok(octets)) if !octets.is_empty() => self.buffer.extend(octets),
                Some(Err(e)) => {
                    self.ended = true;
                    return Err(e);
                }
                _ => self.ended = true,
            }
        }
    }
}

/// The size of the host's terminal, which the console shows in `ROWS` and
/// `COLUMNS` (spec §9.8). The host may change it from another thread while
/// the machine runs; 0 means unknown.
#[derive(Debug, Default)]
pub struct WindowSize {
    rows: AtomicU16,
    columns: AtomicU16,
}

impl WindowSize {
    /// Sets the size.
    pub fn set(&self, rows: u16, columns: u16) {
        self.rows.store(rows, Ordering::Relaxed);
        self.columns.store(columns, Ordering::Relaxed);
    }

    /// The rows and the columns.
    #[must_use]
    pub fn get(&self) -> (u16, u16) {
        (
            self.rows.load(Ordering::Relaxed),
            self.columns.load(Ordering::Relaxed),
        )
    }
}

/// The rows and columns of the terminal the host process runs in, asked
/// with `stty size` on `/dev/tty`; `None` without a terminal.
#[must_use]
pub fn terminal_size() -> Option<(u16, u16)> {
    let tty = std::fs::File::open("/dev/tty").ok()?;
    let out = std::process::Command::new("stty")
        .arg("size")
        .stdin(tty)
        .stderr(std::process::Stdio::null())
        .output()
        .ok()?;
    let text = String::from_utf8(out.stdout).ok()?;
    let mut words = text.split_whitespace();
    let rows = words.next()?.parse().ok()?;
    let columns = words.next()?.parse().ok()?;
    Some((rows, columns))
}

/// Keeps `size` equal to the host's terminal size: sets it now, and starts
/// a thread that asks again twice a second. Without a terminal, leaves it
/// 0 and starts nothing.
pub fn follow_terminal_size(size: &Arc<WindowSize>) {
    let Some((rows, columns)) = terminal_size() else {
        return;
    };
    size.set(rows, columns);
    let weak = Arc::downgrade(size);
    thread::spawn(move || {
        loop {
            thread::sleep(std::time::Duration::from_millis(500));
            let (Some(size), Some((rows, columns))) = (weak.upgrade(), terminal_size()) else {
                return;
            };
            size.set(rows, columns);
        }
    });
}

/// The console: `TX` at offset 0, `RX` at offset 3, `ROWS` at 6 and
/// `COLUMNS` at 9 (spec §9.8). It is interrupt source 1.
#[derive(Debug)]
pub struct Console<R, W> {
    input: RefCell<Pending<R>>,
    output: RefCell<W>,
    error: Option<io::Error>,
    size: Arc<WindowSize>,
    /// Output was written since the last flush.
    unflushed: Cell<bool>,
}

/// The input stream and the octet `RX` shows, read only when first needed.
#[derive(Debug)]
struct Pending<R> {
    reader: R,
    /// The next octet, or −1 at end of input, once it has been read.
    next: Option<i16>,
    error: Option<io::Error>,
}

impl<R: Input> Pending<R> {
    /// The octet `RX` shows: the next input octet, or −1 at the end; `None`
    /// if nothing has arrived and `wait` is false. A host read error counts
    /// as the end of input and is kept for the platform.
    fn peek(&mut self, wait: bool) -> Option<i16> {
        if self.next.is_none() {
            self.next = match self.reader.next(wait) {
                Ok(Arrival::Octet(octet)) => Some(i16::from(octet)),
                Ok(Arrival::End) => Some(-1),
                Ok(Arrival::NotYet) => None,
                Err(e) => {
                    self.error.get_or_insert(e);
                    Some(-1)
                }
            };
        }
        self.next
    }
}

/// The offset of `TX`.
pub const TX: Offset = 0;
/// The offset of `RX`.
pub const RX: Offset = 3;
/// The offset of `ROWS`: the rows of the host's terminal, or 0.
pub const ROWS: Offset = 6;
/// The offset of `COLUMNS`: the columns of the host's terminal, or 0.
pub const COLUMNS: Offset = 9;

impl<R: Input, W: Write> Console<R, W> {
    /// A console that reads `input` and writes `output`.
    pub fn new(input: R, output: W) -> Self {
        Self {
            input: RefCell::new(Pending {
                reader: input,
                next: None,
                error: None,
            }),
            output: RefCell::new(output),
            error: None,
            size: Arc::new(WindowSize {
                rows: AtomicU16::new(0),
                columns: AtomicU16::new(0),
            }),
            unflushed: Cell::new(false),
        }
    }

    /// Another console in the same state.
    #[must_use]
    pub fn copy(&self) -> Self
    where
        R: Clone,
        W: Clone,
    {
        let input = self.input.borrow();
        let (rows, columns) = self.size.get();
        let copy = Self::new(input.reader.clone(), self.output.borrow().clone());
        copy.input.borrow_mut().next = input.next;
        copy.size.set(rows, columns);
        copy.unflushed.set(self.unflushed.get());
        copy
    }

    /// Whether `offset` is a register.
    #[must_use]
    pub const fn has(offset: Offset) -> bool {
        matches!(offset, TX | RX | ROWS | COLUMNS)
    }

    /// The size that `ROWS` and `COLUMNS` show, shared with the host.
    #[must_use]
    pub fn window_size(&self) -> Arc<WindowSize> {
        Arc::clone(&self.size)
    }

    /// Reads a register.
    pub fn read(&self, offset: Offset) -> Word {
        match offset {
            RX => {
                // What was written so far should reach the user before the
                // program waits for input. A flush error shows on the next write.
                let _ = self.output.borrow_mut().flush();
                let octet = self.input.borrow_mut().peek(true).unwrap_or(-1);
                small(octet.into())
            }
            ROWS => small(self.size.get().0.into()),
            COLUMNS => small(self.size.get().1.into()),
            _ => Word::ZERO,
        }
    }

    /// Writes a register.
    pub fn write(&mut self, offset: Offset, value: Word) {
        match offset {
            TX => {
                if let Ok(octet) = u8::try_from(value.value()) {
                    let output = self.output.get_mut();
                    let line = octet == b'\n';
                    let result = output
                        .write_all(&[octet])
                        .and_then(|()| if line { output.flush() } else { Ok(()) });
                    self.unflushed.set(!line);
                    if let Err(e) = result {
                        self.error.get_or_insert(e);
                    }
                }
            }
            RX => {
                let input = self.input.get_mut();
                input.peek(true);
                input.next = None;
            }
            _ => {}
        }
    }

    /// Whether interrupt source 1 is pending: `RX` shows an octet or the end
    /// of input (spec §9.8). When nothing has arrived, output that does not
    /// end a line is flushed, so that a prompt or a screen shows while the
    /// machine waits for the user.
    pub fn pending(&self) -> bool {
        let arrived = self.input.borrow_mut().peek(false).is_some();
        if !arrived && self.unflushed.replace(false) {
            // A flush error shows on the next write.
            let _ = self.output.borrow_mut().flush();
        }
        arrived
    }

    /// Whether input may arrive at any time from the host.
    pub fn is_asynchronous(&self) -> bool {
        self.input.borrow().reader.is_asynchronous()
    }

    /// Whether the next instruction could find input that has not arrived
    /// now: nothing is there, and arrival may depend on the instructions run.
    pub fn must_poll(&self) -> bool {
        let input = self.input.borrow();
        input.next.is_none() && !input.reader.is_asynchronous()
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

/// The most harts that the platform may have (spec §9.6).
pub const MAX_HARTS: usize = 9;

/// The hart whose register is at `offset`, if the registers of the harts,
/// a word each, start at `first`.
const fn hart_at(offset: Offset, first: Offset) -> Option<usize> {
    let i = offset - first;
    if i >= 0 && i % 3 == 0 && i / 3 < MAX_HARTS as Offset {
        Some((i / 3) as usize)
    } else {
        None
    }
}

/// The timer: `TIME` at offset 0, and `TIMECMP` of each hart from offset 3
/// on (spec §9.8).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Timer {
    time: Word,
    timecmp: [Word; MAX_HARTS],
}

/// The offset of `TIME`.
pub const TIME: Offset = 0;
/// The offset of `TIMECMP` of hart 0.
pub const TIMECMP: Offset = 3;

impl Timer {
    /// The timer at reset: `TIME` = 0, `TIMECMP` = the largest word.
    #[must_use]
    pub const fn new() -> Self {
        Self {
            time: Word::ZERO,
            timecmp: [TIMECMP_RESET; MAX_HARTS],
        }
    }

    /// Whether `offset` is a register.
    #[must_use]
    pub const fn has(offset: Offset) -> bool {
        offset == TIME || hart_at(offset, TIMECMP).is_some()
    }

    /// Reads a register.
    #[must_use]
    pub const fn read(&self, offset: Offset) -> Word {
        match hart_at(offset, TIMECMP) {
            Some(hart) => self.timecmp[hart],
            None if offset == TIME => self.time,
            None => Word::ZERO,
        }
    }

    /// Writes a register. `TIME` ignores writes.
    pub const fn write(&mut self, offset: Offset, value: Word) {
        if let Some(hart) = hart_at(offset, TIMECMP) {
            self.timecmp[hart] = value;
        }
    }

    /// Advances `TIME` by one tick.
    pub const fn tick(&mut self) {
        self.time = self.time.wrapping_add(1);
    }

    /// Advances `TIME` by `n` ticks.
    pub const fn advance(&mut self, n: u32) {
        self.time = self.time.wrapping_add(n as i64);
    }

    /// The ticks until `TIME` reaches `TIMECMP` of `hart`, or 0 if it has.
    #[must_use]
    pub const fn ticks_left(&self, hart: usize) -> u64 {
        let left = self.timecmp[hart].value() - self.time.value();
        if left > 0 { left as u64 } else { 0 }
    }

    /// Advances `TIME` to `time`, if it is later: how a timer that follows
    /// the host's clock moves (spec §9.8).
    pub fn advance_to(&mut self, time: Word) {
        if time > self.time {
            self.time = time;
        }
    }

    /// Whether the M timer interrupt of `hart` is pending: `TIME` ≥ its
    /// `TIMECMP`.
    #[must_use]
    pub fn pending(&self, hart: usize) -> bool {
        self.time >= self.timecmp[hart]
    }
}

impl Default for Timer {
    fn default() -> Self {
        Self::new()
    }
}

/// The real-time clock: `EPOCH` at offset 0, `FREQUENCY` at offset 3
/// (spec §9.8). Both are read-only.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Rtc {
    epoch: Word,
}

/// The offset of `EPOCH`: the seconds since 1970-01-01 00:00:00 UTC at
/// reset.
pub const EPOCH: Offset = 0;
/// The offset of `FREQUENCY`: the nominal ticks of `TIME` in a second.
pub const FREQUENCY: Offset = 3;
/// `FREQUENCY` on TVM, whose `TIME` counts instructions: a nominal
/// million a second.
pub const TVM_FREQUENCY: i64 = 1_000_000;

impl Rtc {
    /// A clock whose `EPOCH` is `epoch`.
    #[must_use]
    pub const fn new(epoch: Word) -> Self {
        Self { epoch }
    }

    /// Whether `offset` is a register.
    #[must_use]
    pub const fn has(offset: Offset) -> bool {
        matches!(offset, EPOCH | FREQUENCY)
    }

    /// Reads a register.
    #[must_use]
    pub fn read(&self, offset: Offset) -> Word {
        match offset {
            EPOCH => self.epoch,
            FREQUENCY => Word::new(TVM_FREQUENCY.into()).expect("a word"),
            _ => Word::ZERO,
        }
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

/// The interrupt sources (spec §9.8).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Source {
    /// Console input.
    Console = 1,
    /// The disk.
    Disk = 2,
    /// The pointer.
    Pointer = 3,
    /// The screen, when a list ends.
    Screen = 4,
    /// The network card, while a frame waits.
    Network = 5,
}

impl Source {
    /// Every source.
    pub const ALL: [Self; 5] = [
        Self::Console,
        Self::Disk,
        Self::Pointer,
        Self::Screen,
        Self::Network,
    ];

    /// The source's number, which is its trit in `PENDING` and `ENABLE`.
    #[must_use]
    pub const fn number(self) -> u32 {
        self as u32
    }
}

/// The interrupt controller: `PENDING` at offset 0, `ENABLE` at offset 3,
/// `HARTS` at offset 6 and `CALL` of each hart from offset 9 on
/// (spec §9.8). `PENDING` comes from the devices, so the platform reads it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct InterruptController {
    enable: Word,
    /// `ENABLE` as a bit mask, bit *n* for source *n*.
    bits: u8,
    /// Which harts are called: their `CALL` is 1.
    calls: [bool; MAX_HARTS],
}

/// The offset of `PENDING`.
pub const PENDING: Offset = 0;
/// The offset of `ENABLE`.
pub const ENABLE: Offset = 3;
/// The offset of `HARTS`.
pub const HARTS: Offset = 6;
/// The offset of `CALL` of hart 0.
pub const CALL: Offset = 9;

/// The word whose trit *n* is 1 for each source *n* in `sources`.
#[must_use]
pub fn source_mask(sources: impl IntoIterator<Item = Source>) -> Word {
    let mut trits = Word::ZERO.to_trits();
    for s in sources {
        trits[s.number() as usize] = Trit::Pos;
    }
    Word::from_trits(&trits)
}

impl InterruptController {
    /// Whether `offset` is a register.
    #[must_use]
    pub const fn has(offset: Offset) -> bool {
        matches!(offset, PENDING | ENABLE | HARTS) || hart_at(offset, CALL).is_some()
    }

    /// `ENABLE`.
    #[must_use]
    pub const fn enable(&self) -> Word {
        self.enable
    }

    /// Whether `hart` is called: its M software interrupt is pending.
    #[must_use]
    pub const fn called(&self, hart: usize) -> bool {
        self.calls[hart]
    }

    /// Reads `CALL` of a hart at `offset`.
    #[must_use]
    pub fn read_call(&self, offset: Offset) -> Word {
        let called = hart_at(offset, CALL).is_some_and(|hart| self.calls[hart]);
        Word::from(i32::from(called))
    }

    /// Whether `source` is enabled.
    #[must_use]
    pub const fn enabled(&self, source: Source) -> bool {
        self.bits & (1 << source.number()) != 0
    }

    /// Writes a register: `ENABLE` keeps the sources whose trit is 1, and
    /// `CALL` is 1 after 1, and 0 after any other value.
    pub fn write(&mut self, offset: Offset, value: Word) {
        if let Some(hart) = hart_at(offset, CALL) {
            self.calls[hart] = value.value() == 1;
        }
        if offset == ENABLE {
            let on: Vec<Source> = Source::ALL
                .into_iter()
                .filter(|s| value.trit(s.number()) == Trit::Pos)
                .collect();
            self.bits = on.iter().fold(0, |b, s| b | 1 << s.number());
            self.enable = source_mask(on);
        }
    }
}

/// The host side of a disk: a file, or any stream that can seek.
pub trait Storage: Read + Write + Seek {}
impl<T: Read + Write + Seek> Storage for T {}

/// The number of trytes in a block: one page (spec §9.8).
pub const BLOCK_TRYTES: usize = 2187;
/// The number of octets a block takes in a disk image (spec §9.8).
pub const BLOCK_OCTETS: u64 = 2 * BLOCK_TRYTES as u64;

/// The disk: `BLOCK`, `ADDRESS`, `COMMAND`, `STATUS` and `COUNT` at offsets
/// 0 to 12 (spec §9.8). It is interrupt source 2.
///
/// A transfer takes the ticks of its latency, 0 unless
/// [`set_latency`](Self::set_latency) says more (ADR-0087). The block moves
/// at the end of them, all at once: software that looks at the page before,
/// or changes it, gets what the spec does not promise.
pub struct Disk {
    storage: Option<Box<dyn Storage>>,
    count: u64,
    block: Word,
    address: Word,
    status: Word,
    latency: u64,
    /// The transfer that goes on, if any.
    going: Option<Transfer>,
    error: Option<io::Error>,
}

/// A command that was accepted, and when it finishes.
#[derive(Clone, Copy, Debug)]
struct Transfer {
    into_ram: bool,
    block: Word,
    address: Word,
    due: Word,
}

impl core::fmt::Debug for Disk {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.debug_struct("Disk")
            .field("count", &self.count)
            .field("block", &self.block)
            .field("address", &self.address)
            .field("status", &self.status)
            .finish_non_exhaustive()
    }
}

/// The offset of `BLOCK`.
pub const BLOCK: Offset = 0;
/// The offset of `ADDRESS`.
pub const ADDRESS: Offset = 3;
/// The offset of `COMMAND`.
pub const COMMAND: Offset = 6;
/// The offset of `STATUS`.
pub const STATUS: Offset = 9;
/// The offset of `COUNT`.
pub const COUNT: Offset = 12;

/// Why a disk could not be attached.
#[derive(Debug)]
pub enum DiskError {
    /// The image's length is not a multiple of [`BLOCK_OCTETS`].
    Length(u64),
    /// The host could not seek in the image.
    Io(io::Error),
}

impl core::fmt::Display for DiskError {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        match self {
            Self::Length(n) => write!(
                f,
                "a disk image's length must be a multiple of {BLOCK_OCTETS} octets, not {n}"
            ),
            Self::Io(e) => write!(f, "{e}"),
        }
    }
}

impl std::error::Error for DiskError {}

impl Disk {
    /// No disk: `COUNT` is 0, so every command fails.
    #[must_use]
    pub const fn none() -> Self {
        Self {
            storage: None,
            count: 0,
            block: Word::ZERO,
            address: Word::ZERO,
            status: Word::ZERO,
            latency: 0,
            going: None,
            error: None,
        }
    }

    /// Another disk in the same state, kept in `storage`, which holds the same
    /// image.
    #[must_use]
    pub fn copy(&self, storage: Option<Box<dyn Storage>>) -> Self {
        Self {
            storage,
            error: None,
            ..*self
        }
    }

    /// Makes each transfer from now on take `ticks` of the timer.
    pub fn set_latency(&mut self, ticks: u32) {
        self.latency = ticks.into();
    }

    /// A disk kept in `storage`, a disk image of spec §9.8.
    ///
    /// # Errors
    ///
    /// Returns [`DiskError::Length`] if the image is not a whole number of
    /// blocks, or the host's error if it cannot seek.
    pub fn new(mut storage: Box<dyn Storage>) -> Result<Self, DiskError> {
        let len = storage.seek(SeekFrom::End(0)).map_err(DiskError::Io)?;
        if len % BLOCK_OCTETS != 0 {
            return Err(DiskError::Length(len));
        }
        Ok(Self {
            storage: Some(storage),
            count: len / BLOCK_OCTETS,
            ..Self::none()
        })
    }

    /// Whether `offset` is a register.
    #[must_use]
    pub const fn has(offset: Offset) -> bool {
        matches!(offset, BLOCK | ADDRESS | COMMAND | STATUS | COUNT)
    }

    /// Reads a register.
    #[must_use]
    pub fn read(&self, offset: Offset) -> Word {
        match offset {
            BLOCK => self.block,
            ADDRESS => self.address,
            STATUS => self.status,
            COUNT => Word::new(self.count.into()).expect("a block count fits a word"),
            _ => Word::ZERO,
        }
    }

    /// Writes a register, when the timer's `TIME` is `now`. Without latency a
    /// command moves its block to or from `ram` at once; the result is
    /// whether it wrote RAM, which ends the hart's reservation.
    pub fn write(
        &mut self,
        offset: Offset,
        value: Word,
        now: Word,
        ram: &mut crate::bus::Ram,
    ) -> bool {
        match offset {
            BLOCK => self.block = value,
            ADDRESS => self.address = value,
            STATUS => self.status = Word::ZERO,
            COMMAND if self.status == Word::ZERO && self.going.is_none() => {
                let into_ram = match value.value() {
                    1 => true,
                    -1 => false,
                    _ => return false,
                };
                let due = i128::from(now.value()) + i128::from(self.latency);
                self.going = Some(Transfer {
                    into_ram,
                    block: self.block,
                    address: self.address,
                    due: Word::new(due).unwrap_or(Word::MAX),
                });
                return self.advance(now, ram);
            }
            _ => {}
        }
        false
    }

    /// The ticks after `now` until the transfer that goes on finishes.
    #[must_use]
    pub fn ticks_left(&self, now: Word) -> Option<u64> {
        let left = |t: Transfer| u64::try_from(t.due.value() - now.value()).unwrap_or(0);
        self.going.map(left)
    }

    /// Finishes the transfer that goes on, if `TIME` has reached its end.
    /// Returns whether it wrote RAM.
    pub fn advance(&mut self, now: Word, ram: &mut crate::bus::Ram) -> bool {
        let Some(t) = self.going.take_if(|t| t.due <= now) else {
            return false;
        };
        let ok = self.transfer(t, ram);
        self.status = small(if ok { 1 } else { -1 });
        ok && t.into_ram
    }

    /// Whether interrupt source 2 is pending: `STATUS` is not 0.
    #[must_use]
    pub fn pending(&self) -> bool {
        self.status != Word::ZERO
    }

    /// Takes the first host I/O error since the last call, if any.
    pub fn take_error(&mut self) -> Option<io::Error> {
        self.error.take()
    }

    /// Moves the block of `t` to or from its page. Returns whether the command
    /// succeeded.
    fn transfer(&mut self, t: Transfer, ram: &mut crate::bus::Ram) -> bool {
        let Ok(block) = u64::try_from(t.block.value()) else {
            return false;
        };
        if block >= self.count || t.address.value() % BLOCK_TRYTES as i64 != 0 {
            return false;
        }
        let (Some(storage), Some(page)) = (
            self.storage.as_mut(),
            ram.range_mut(t.address, BLOCK_TRYTES),
        ) else {
            return false;
        };
        let result = if t.into_ram {
            read_block(storage.as_mut(), block, page)
        } else {
            write_block(storage.as_mut(), block, page)
        };
        match result {
            Ok(ok) => ok,
            Err(e) => {
                self.error.get_or_insert(e);
                false
            }
        }
    }
}

/// Reads block `block` into `page`, unless it holds an integer that is not
/// a tryte. Returns whether it did.
fn read_block(storage: &mut dyn Storage, block: u64, page: &mut [Tryte]) -> io::Result<bool> {
    let mut octets = vec![0_u8; BLOCK_OCTETS as usize];
    storage.seek(SeekFrom::Start(block * BLOCK_OCTETS))?;
    storage.read_exact(&mut octets)?;
    let trytes: Option<Vec<Tryte>> = octets
        .chunks_exact(2)
        .map(|pair| Tryte::new(i16::from_le_bytes([pair[0], pair[1]]).into()))
        .collect();
    let Some(trytes) = trytes else {
        return Ok(false);
    };
    page.copy_from_slice(&trytes);
    Ok(true)
}

/// Writes `page` to block `block`, through to the host.
fn write_block(storage: &mut dyn Storage, block: u64, page: &[Tryte]) -> io::Result<bool> {
    let octets: Vec<u8> = page.iter().flat_map(|t| t.value().to_le_bytes()).collect();
    storage.seek(SeekFrom::Start(block * BLOCK_OCTETS))?;
    storage.write_all(&octets)?;
    storage.flush()?;
    Ok(true)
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
        assert!(!t.pending(0));
        t.write(TIMECMP, w(2));
        t.write(TIME, w(100));
        t.tick();
        assert!(!t.pending(0));
        t.tick();
        assert!(t.pending(0));
        assert_eq!(t.read(TIME), w(2));
    }

    #[test]
    fn console_input_is_pending_once_it_has_arrived() {
        let c = Console::new(&b"x"[..], Vec::new());
        assert!(c.pending());
        let (sender, chunks) = mpsc::channel();
        let input = HostInput {
            chunks,
            buffer: VecDeque::new(),
            ended: false,
        };
        let mut c = Console::new(input, Vec::new());
        assert!(!c.pending(), "nothing has arrived");
        sender.send(Ok(b"a".to_vec())).unwrap();
        assert!(c.pending());
        assert_eq!(c.read(RX), w(97));
        c.write(RX, Word::ZERO);
        assert!(!c.pending());
        drop(sender);
        assert!(c.pending(), "the end of input is pending");
        assert_eq!(c.read(RX), w(-1));
    }

    #[test]
    fn enable_keeps_only_sources() {
        let mut ic = InterruptController::default();
        // Trits 0 to 5 all 1, 0t111111 (= 364): only sources 1 to 5 stay,
        // 0t111110 (= 363).
        ic.write(ENABLE, w(364));
        assert_eq!(ic.enable(), w(363));
        assert!(ic.enabled(Source::Disk));
        // −1 in trit 1, 0tT0 (= −3), enables nothing.
        ic.write(ENABLE, w(-3));
        assert_eq!(ic.enable(), Word::ZERO);
    }

    fn disk(blocks: u64) -> Disk {
        let image = vec![0_u8; (blocks * BLOCK_OCTETS) as usize];
        Disk::new(Box::new(io::Cursor::new(image))).unwrap()
    }

    #[test]
    fn a_disk_moves_whole_pages() {
        let base = Word::new(19683).unwrap();
        let mut ram = crate::bus::Ram::new(base, 3 * BLOCK_TRYTES);
        let mut d = disk(2);
        assert_eq!(d.read(COUNT), w(2));
        // Write the page at 19 683 with a pattern to block 1.
        for (i, t) in ram
            .range_mut(base, BLOCK_TRYTES)
            .unwrap()
            .iter_mut()
            .enumerate()
        {
            *t = Tryte::new(i as i128 - 1000).unwrap();
        }
        d.write(BLOCK, w(1), w(0), &mut ram);
        d.write(ADDRESS, w(19683), w(0), &mut ram);
        assert!(
            !d.write(COMMAND, w(-1), w(0), &mut ram),
            "a write leaves RAM alone"
        );
        assert_eq!(d.read(STATUS), w(1));
        assert!(d.pending());
        // A command while STATUS is not 0 is ignored.
        d.write(ADDRESS, w(21870), w(0), &mut ram);
        assert!(!d.write(COMMAND, w(1), w(0), &mut ram));
        d.write(STATUS, w(5), w(0), &mut ram);
        assert!(!d.pending());
        assert!(d.write(COMMAND, w(1), w(0), &mut ram));
        let page = ram.as_slice();
        assert_eq!(page[BLOCK_TRYTES..2 * BLOCK_TRYTES], page[..BLOCK_TRYTES]);
    }

    #[test]
    fn a_transfer_takes_its_latency() {
        let base = Word::new(19683).unwrap();
        let mut ram = crate::bus::Ram::new(base, 2 * BLOCK_TRYTES);
        let mut d = disk(2);
        d.set_latency(10);
        ram.range_mut(base, 1).unwrap()[0] = Tryte::new(7).unwrap();
        d.write(ADDRESS, base, w(5), &mut ram);
        assert!(!d.write(COMMAND, w(-1), w(5), &mut ram));
        assert_eq!((d.read(STATUS), d.pending()), (Word::ZERO, false));
        assert_eq!(d.ticks_left(w(6)), Some(9));
        // Neither the registers nor another command change what goes on.
        d.write(BLOCK, w(1), w(6), &mut ram);
        d.write(COMMAND, w(1), w(6), &mut ram);
        d.write(STATUS, w(0), w(6), &mut ram);
        assert!(!d.advance(w(14), &mut ram));
        assert_eq!(d.read(STATUS), Word::ZERO);
        assert!(!d.advance(w(15), &mut ram), "a write leaves RAM alone");
        assert_eq!((d.read(STATUS), d.ticks_left(w(15))), (w(1), None));
        // Block 0 has it: read it into the next page.
        d.write(STATUS, w(0), w(15), &mut ram);
        d.write(BLOCK, w(0), w(15), &mut ram);
        d.write(ADDRESS, w(21870), w(15), &mut ram);
        d.write(COMMAND, w(1), w(15), &mut ram);
        assert!(d.advance(w(30), &mut ram), "RAM changed");
        assert_eq!(ram.as_slice()[BLOCK_TRYTES], Tryte::new(7).unwrap());
        // A command that fails takes as long.
        d.write(STATUS, w(0), w(30), &mut ram);
        d.write(BLOCK, w(2), w(30), &mut ram);
        d.write(COMMAND, w(1), w(30), &mut ram);
        assert_eq!(d.read(STATUS), Word::ZERO);
        assert!(!d.advance(w(40), &mut ram));
        assert_eq!(d.read(STATUS), w(-1));
    }

    #[test]
    fn a_disk_command_can_fail() {
        let base = Word::new(19683).unwrap();
        let mut ram = crate::bus::Ram::new(base, BLOCK_TRYTES);
        let mut d = disk(1);
        let mut fails = |d: &mut Disk, block, address| {
            d.write(STATUS, Word::ZERO, w(0), &mut ram);
            d.write(BLOCK, w(block), w(0), &mut ram);
            d.write(ADDRESS, w(address), w(0), &mut ram);
            d.write(COMMAND, w(1), w(0), &mut ram);
            d.read(STATUS) == w(-1)
        };
        assert!(!fails(&mut d, 0, 19683));
        assert!(fails(&mut d, 1, 19683), "no block 1");
        assert!(fails(&mut d, -1, 19683), "no block −1");
        assert!(fails(&mut d, 0, 19686), "not a page");
        assert!(fails(&mut d, 0, 21870), "not RAM");
        assert!(fails(&mut Disk::none(), 0, 19683), "no disk");
    }

    #[test]
    fn a_disk_image_holds_trytes_as_little_endian_pairs() {
        let mut image = vec![0_u8; BLOCK_OCTETS as usize];
        image[..4].copy_from_slice(&[0xD7, 0xFC, 0x71, 0x26]); // −809, 9841
        let base = Word::new(19683).unwrap();
        let mut ram = crate::bus::Ram::new(base, BLOCK_TRYTES);
        let mut d = Disk::new(Box::new(io::Cursor::new(image.clone()))).unwrap();
        d.write(ADDRESS, base, w(0), &mut ram);
        d.write(COMMAND, w(1), w(0), &mut ram);
        assert_eq!(ram.as_slice()[..2], [Tryte::new(-809).unwrap(), Tryte::MAX]);
        // 9842 is not a tryte: 0x2672.
        image[2] = 0x72;
        let mut d = Disk::new(Box::new(io::Cursor::new(image))).unwrap();
        d.write(ADDRESS, base, w(0), &mut ram);
        d.write(COMMAND, w(1), w(0), &mut ram);
        assert_eq!(d.read(STATUS), w(-1));
        let odd = Disk::new(Box::new(io::Cursor::new(vec![0_u8; 3])));
        assert!(matches!(odd, Err(DiskError::Length(3))));
    }

    #[test]
    fn power_wraps_the_status() {
        let mut p = Power::default();
        assert_eq!(p.exit(), None);
        p.write(EXIT, w(-1));
        assert_eq!(p.exit(), Some(255));
    }
}
