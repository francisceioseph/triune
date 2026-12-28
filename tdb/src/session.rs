//! A machine whose time can be chosen (ADR-0120).
//!
//! A run of the machine is a sequence of **events**: instructions and
//! interrupts, one after another, of all its harts. Without real time a run
//! repeats exactly, so its state after any number of events can be made again:
//! from the last copy of the machine that was kept before it, by running on.
//! What was typed belongs to the run too, each octet with the event at which it
//! came.

use std::cell::{Cell, RefCell};
use std::io::{self, Read, Seek, SeekFrom, Write};
use std::rc::Rc;

use tvm::device::{Arrival, BLOCK_OCTETS, Disk, DiskError, Input};
use tvm::hart::Hart;
use tvm::image::Image;
use tvm::machine::{BootError, Config, Stop};
use tvm::platform::System;

/// How many copies of the machine are kept: each takes the memory that the
/// machine does.
const COPIES: usize = 16;
/// The events between two copies at first. It doubles whenever there would be
/// too many of them.
const FIRST_SPACING: u64 = 1 << 21;
/// Going back runs at least this many events again before a copy is kept close
/// to where it went, since more steps back are likely.
const FAR: u64 = 1 << 18;
/// How far before that place the copy is.
const NEAR: u64 = 1 << 12;

/// What was typed, and how much of it has come.
#[derive(Debug, Default)]
struct Keys {
    /// Each octet, with the event at which it came.
    typed: RefCell<Vec<(u64, u8)>>,
    /// How many of them have come by now.
    arrived: Cell<usize>,
}

/// The console's input: what was typed.
#[derive(Clone, Debug)]
pub struct Typed {
    keys: Rc<Keys>,
    /// How many the machine has taken.
    taken: usize,
}

impl Input for Typed {
    fn next(&mut self, wait: bool) -> io::Result<Arrival> {
        if self.taken < self.keys.arrived.get() {
            self.taken += 1;
            return Ok(Arrival::Octet(self.keys.typed.borrow()[self.taken - 1].1));
        }
        // Nobody can type while the machine waits in an instruction.
        Ok(if wait { Arrival::End } else { Arrival::NotYet })
    }

    fn is_asynchronous(&self) -> bool {
        true
    }
}

/// The console's output. What a repeated stretch writes is there already.
#[derive(Clone, Debug, Default)]
pub struct Written {
    text: Rc<RefCell<Vec<u8>>>,
    /// How much the machine has written by now.
    len: usize,
}

impl Write for Written {
    fn write(&mut self, octets: &[u8]) -> io::Result<usize> {
        let mut text = self.text.borrow_mut();
        for &o in octets {
            if self.len == text.len() {
                text.push(o);
            }
            self.len += 1;
        }
        Ok(octets.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

/// The image of a disk, in blocks that copies share until one changes.
type Blocks = Vec<Rc<[u8]>>;

/// The disk of the machine that runs.
struct Handle {
    blocks: Rc<RefCell<Blocks>>,
    at: u64,
}

impl Handle {
    /// The block and the offset in it of the position, and how many octets of
    /// `len` are in that block.
    fn place(&self, len: usize) -> Option<(usize, usize, usize)> {
        let block = usize::try_from(self.at / BLOCK_OCTETS).ok()?;
        let offset = (self.at % BLOCK_OCTETS) as usize;
        (block < self.blocks.borrow().len())
            .then(|| (block, offset, len.min(BLOCK_OCTETS as usize - offset)))
    }
}

impl Read for Handle {
    fn read(&mut self, to: &mut [u8]) -> io::Result<usize> {
        let Some((block, offset, n)) = self.place(to.len()) else {
            return Ok(0);
        };
        to[..n].copy_from_slice(&self.blocks.borrow()[block][offset..offset + n]);
        self.at += n as u64;
        Ok(n)
    }
}

impl Write for Handle {
    fn write(&mut self, from: &[u8]) -> io::Result<usize> {
        let Some((block, offset, n)) = self.place(from.len()) else {
            return Ok(0);
        };
        let mut octets = self.blocks.borrow()[block].to_vec();
        octets[offset..offset + n].copy_from_slice(&from[..n]);
        self.blocks.borrow_mut()[block] = octets.into();
        self.at += n as u64;
        Ok(n)
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

impl Seek for Handle {
    fn seek(&mut self, to: SeekFrom) -> io::Result<u64> {
        let len = self.blocks.borrow().len() as u64 * BLOCK_OCTETS;
        let at = match to {
            SeekFrom::Start(at) => Some(at),
            SeekFrom::End(by) => len.checked_add_signed(by),
            SeekFrom::Current(by) => self.at.checked_add_signed(by),
        };
        self.at = at.ok_or(io::ErrorKind::InvalidInput)?;
        Ok(self.at)
    }
}

/// The machine that a [`Session`] runs.
pub type Machine = System<Typed, Written>;

/// The machine at some event.
struct Copy {
    system: Machine,
    disk: Blocks,
}

/// Why a session did not begin.
#[derive(Debug)]
pub enum StartError {
    /// The machine does not take its images.
    Boot(BootError),
    /// The disk image is not one.
    Disk(DiskError),
}

impl core::fmt::Display for StartError {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        match self {
            Self::Boot(e) => write!(f, "{e}"),
            Self::Disk(e) => write!(f, "{e}"),
        }
    }
}

impl std::error::Error for StartError {}

/// A machine, and its past.
pub struct Session {
    system: Machine,
    disk: Rc<RefCell<Blocks>>,
    keys: Rc<Keys>,
    /// In the order of their events. The first is the machine at reset.
    copies: Vec<Copy>,
    spacing: u64,
    /// The copy close to the place where going back went.
    near: Option<Copy>,
    /// Where the machine stopped, and why, once it has.
    end: Option<(u64, Stop)>,
    /// How much of the output [`Session::news`] has given.
    told: usize,
    /// Whether the machine went back to where it is since something was typed.
    returned: bool,
}

impl core::fmt::Debug for Session {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.debug_struct("Session")
            .field("now", &self.now())
            .field("copies", &self.copies.len())
            .field("end", &self.end)
            .finish_non_exhaustive()
    }
}

impl Session {
    /// A machine of `harts` harts at reset, whose disk holds `disk` and whose
    /// clock says `epoch`.
    ///
    /// # Errors
    ///
    /// Returns why the images do not make a machine.
    pub fn start(
        firmware: &Image,
        kernel: &Image,
        disk: &[u8],
        harts: usize,
        epoch: tisa::Word,
    ) -> Result<Self, StartError> {
        let keys = Rc::new(Keys::default());
        let input = Typed {
            keys: Rc::clone(&keys),
            taken: 0,
        };
        let output = Written::default();
        let mut system = System::boot(Config::default(), firmware, Some(kernel), input, output)
            .map_err(StartError::Boot)?;
        if disk.len() as u64 % BLOCK_OCTETS != 0 {
            return Err(StartError::Disk(DiskError::Length(disk.len() as u64)));
        }
        let blocks: Blocks = disk.chunks(BLOCK_OCTETS as usize).map(Rc::from).collect();
        let blocks = Rc::new(RefCell::new(blocks));
        let mut device = Disk::new(Box::new(Handle {
            blocks: Rc::clone(&blocks),
            at: 0,
        }))
        .map_err(StartError::Disk)?;
        // As `tos run` has it.
        device.set_latency(100);
        system.attach_disk(device);
        system.set_epoch(epoch);
        system.set_harts(harts);
        let mut session = Self {
            system,
            disk: blocks,
            keys,
            copies: Vec::new(),
            spacing: FIRST_SPACING,
            near: None,
            end: None,
            told: 0,
            returned: false,
        };
        let first = session.copy();
        session.copies.push(first);
        Ok(session)
    }

    /// The machine now.
    #[must_use]
    pub const fn system(&self) -> &Machine {
        &self.system
    }

    /// Hart `n` now.
    #[must_use]
    pub fn hart(&self, n: usize) -> &Hart {
        &self.system.harts()[n]
    }

    /// How many events the machine has gone through.
    #[must_use]
    pub const fn now(&self) -> u64 {
        self.system.events()
    }

    /// Why the machine stopped for good, if it has by now.
    #[must_use]
    pub fn stopped(&self) -> Option<Stop> {
        self.end.filter(|e| self.now() >= e.0).map(|e| e.1)
    }

    /// What the machine wrote to the console since the last call, for the first
    /// time.
    pub fn news(&mut self) -> Vec<u8> {
        let board = self.system.board();
        let output = board.console.output();
        let text = output.text.borrow();
        let from = self.told.min(text.len());
        self.told = text.len();
        text[from..].to_vec()
    }

    /// Everything that the machine has written by now.
    #[must_use]
    pub fn output(&self) -> Vec<u8> {
        let output = self.system.board().console.output();
        let text = output.text.borrow();
        text[..output.len].to_vec()
    }

    /// Whether the machine has taken all that was typed.
    #[must_use]
    pub fn typed_all(&self) -> bool {
        let last = self.keys.typed.borrow().last().map(|k| k.0);
        last.is_none_or(|at| at < self.now())
    }

    /// Types `octets` now. If the machine is in its past, the run that came
    /// after is gone: a new one begins here.
    pub fn type_keys(&mut self, octets: &[u8]) {
        let now = self.now();
        let mut typed = self.keys.typed.borrow_mut();
        // What was typed at this very event before the machine came back to it is
        // of the other run.
        let stays = |at: u64| at < now || at == now && !self.returned;
        typed.retain(|k| stays(k.0));
        typed.extend(octets.iter().map(|&o| (now, o)));
        self.keys.arrived.set(typed.len());
        drop(typed);
        self.returned = false;
        self.copies.retain(|c| c.system.events() <= now);
        self.near = self.near.take().filter(|c| c.system.events() <= now);
        self.end = self.end.filter(|e| e.0 <= now);
        let output = self.system.board().console.output();
        output.text.borrow_mut().truncate(output.len);
        self.told = self.told.min(output.len);
    }

    fn copy(&self) -> Copy {
        Copy {
            // A copy that is kept does not run, and needs no disk.
            system: self.system.copy(None),
            disk: self.disk.borrow().clone(),
        }
    }

    /// Makes the machine what it was at the last copy not after event `to`.
    fn restore(&mut self, to: u64) {
        let at = |c: &&Copy| c.system.events() <= to;
        let copy = self.copies.iter().rfind(at).expect("the first is at 0");
        let copy = self
            .near
            .iter()
            .find(|c| at(c) && c.system.events() > copy.system.events())
            .unwrap_or(copy);
        // A new cell: the old machine's disk is the old one's.
        self.disk = Rc::new(RefCell::new(copy.disk.clone()));
        let handle = Handle {
            blocks: Rc::clone(&self.disk),
            at: 0,
        };
        self.system = copy.system.copy(Some(Box::new(handle)));
        self.receive();
    }

    /// Lets what was typed by now arrive, and says when more will.
    fn receive(&self) -> u64 {
        let now = self.now();
        let typed = self.keys.typed.borrow();
        let n = typed.partition_point(|k| k.0 <= now);
        self.keys.arrived.set(n);
        typed.get(n).map_or(u64::MAX, |k| k.0)
    }

    /// Keeps a copy if it is time to.
    fn keep(&mut self) {
        let last = self.copies.last().map_or(0, |c| c.system.events());
        if self.now() < last + self.spacing {
            return;
        }
        if self.copies.len() == COPIES {
            let mut i = 0;
            self.copies.retain(|_| {
                i += 1;
                i % 2 == 1
            });
            self.spacing *= 2;
        } else {
            let copy = self.copy();
            self.copies.push(copy);
        }
    }

    /// Runs up to `count` events, or until the machine stops for good. Returns
    /// whether it can go on.
    ///
    /// # Errors
    ///
    /// Returns an error of the emulator.
    pub fn advance(&mut self, count: u64) -> io::Result<bool> {
        let to = self.now().saturating_add(count);
        while self.now() < to {
            if self.stopped().is_some() {
                return Ok(false);
            }
            let until = self.receive().min(to);
            let last = self.copies.last().map_or(0, |c| c.system.events());
            let until = until.min(last.max(self.now()) + self.spacing);
            if let Some(stop) = self.system.advance(until - self.now())? {
                self.end = Some((self.now(), stop));
                return Ok(false);
            }
            self.keep();
        }
        Ok(true)
    }

    /// Goes to where the machine had gone through `to` events, in its past or
    /// its future. It may stop for good before.
    ///
    /// # Errors
    ///
    /// Returns an error of the emulator.
    pub fn go(&mut self, to: u64) -> io::Result<()> {
        if to < self.now() {
            self.returned = true;
            self.restore(to);
            if to - self.now() > FAR {
                self.advance(to - NEAR - self.now())?;
                self.near = Some(self.copy());
            }
        }
        self.advance(to - self.now())?;
        Ok(())
    }

    /// Runs event by event until `stop` says so of the machine after one, or
    /// the machine stops for good. Returns whether `stop` said so.
    ///
    /// # Errors
    ///
    /// Returns an error of the emulator.
    pub fn until(&mut self, mut stop: impl FnMut(&Machine) -> bool) -> io::Result<bool> {
        loop {
            if self.stopped().is_some() {
                return Ok(false);
            }
            // Up to the next key or copy, nothing but the machine matters.
            let last = self.copies.last().map_or(0, |c| c.system.events());
            let until = self.receive().min(last.max(self.now()) + self.spacing);
            while self.now() < until {
                if let Some(end) = self.system.advance(1)? {
                    self.end = Some((self.now(), end));
                    return Ok(false);
                }
                if stop(&self.system) {
                    self.keep();
                    return Ok(true);
                }
            }
            self.keep();
        }
    }

    /// Runs the past again from its latest stretch to its first, and goes back to
    /// after the last event, up to now, that `found` accepts of the machine then.
    /// `found` sees the machine after every event of a stretch in order, and at its
    /// beginning with `true`, when the answer does not count. Without such an
    /// event, the machine is where it was. Returns whether there was one.
    ///
    /// # Errors
    ///
    /// Returns an error of the emulator.
    pub fn last(&mut self, mut found: impl FnMut(&Machine, bool) -> bool) -> io::Result<bool> {
        let now = self.now();
        let returned = self.returned;
        let mut end = now;
        while end > 0 {
            self.restore(end - 1);
            let start = self.now();
            let mut at = None;
            found(&self.system, true);
            while self.now() < end {
                let until = self.receive().min(end);
                while self.now() < until {
                    self.system.advance(1)?;
                    if found(&self.system, false) {
                        at = Some(self.now());
                    }
                }
            }
            if let Some(at) = at {
                self.returned |= at < now;
                self.go(at)?;
                return Ok(true);
            }
            end = start;
        }
        self.go(now)?;
        self.returned = returned;
        Ok(false)
    }
}
