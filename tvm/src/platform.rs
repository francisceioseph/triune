//! The full platform (spec §9.6 to §9.9): one to nine harts, RAM, a console, a
//! timer, a power controller, an interrupt controller, a disk, a real-time
//! clock, a screen, a pointer and a network card, started from firmware and an
//! optional kernel.
//!
//! [`Board`] is the bus: it sends each physical address to RAM or to a
//! device. [`System`] wires the harts to it, keeps their interrupts in step
//! with the devices, and stops when software writes the power controller's
//! `EXIT`. Several harts take turns in a fixed order (ADR-0112).

use std::cell::Cell;
use std::io::{self, Write};
use std::sync::Arc;
use std::sync::mpsc::Sender;
use std::thread;
use std::time::{Duration, Instant};

use tisa::privileged::Interrupt;
use tisa::{Reg, Tryte, Word};

use crate::bus::{Bus, Ram, Unbacked};
use crate::device::{
    Console, Disk, ENABLE, HARTS, Input, InterruptController, MAX_HARTS, Offset, PENDING, Power,
    Rtc, Source, Storage, TIME, TVM_FREQUENCY, Timer, WindowSize, source_mask,
};
use crate::hart::Hart;
use crate::image::{self, Image};
use crate::machine::{BootError, Config, RAM_BASE, RAM_QUANTUM, Stop, deliver};
use crate::network::Network;
use crate::screen::{Picture, Pointer, PointerEvent, Screen};
use crate::trap::Trap;

/// The base of the console's page: `0hX00` (= −2187) (spec §9.7).
pub const CONSOLE_BASE: Word = Word::new(-2187).expect("a word");
/// The base of the timer's page: `0hU00` (= −4374).
pub const TIMER_BASE: Word = Word::new(-4374).expect("a word");
/// The base of the power controller's page: `0hQ00` (= −6561).
pub const POWER_BASE: Word = Word::new(-6561).expect("a word");
/// The base of the interrupt controller's page: `0hM00` (= −8748).
pub const INTERRUPT_BASE: Word = Word::new(-8748).expect("a word");
/// The base of the disk's page: `0hZC00` (= −10935).
pub const DISK_BASE: Word = Word::new(-10_935).expect("a word");
/// The base of the real-time clock's page: `0hZ900` (= −13122).
pub const RTC_BASE: Word = Word::new(-13_122).expect("a word");
/// The base of the screen's page: `0hZ600` (= −15309).
pub const SCREEN_BASE: Word = Word::new(-15_309).expect("a word");
/// The base of the pointer's page: `0hZ300` (= −17496).
pub const POINTER_BASE: Word = Word::new(-17_496).expect("a word");
/// The base of the network card's page: `0hZ000` (= −19683).
pub const NETWORK_BASE: Word = Word::new(-19_683).expect("a word");
/// The first address of the kernel region: `0h2000` (= 39366).
pub const KERNEL_BASE: Word = Word::new(39_366).expect("a word");
/// The smallest RAM of the full platform: the firmware region and one more
/// block of 3⁹ trytes.
pub const MIN_RAM_SIZE: usize = 2 * RAM_QUANTUM;

/// A device and a register offset in it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Register {
    Console(Offset),
    Timer(Offset),
    Power(Offset),
    Interrupt(Offset),
    Disk(Offset),
    Rtc(Offset),
    Screen(Offset),
    Pointer(Offset),
    Network(Offset),
}

/// The device register at `addr`, if one is there.
fn register(addr: Word) -> Option<Register> {
    let at = |base: Word| addr.value() - base.value();
    let reg = match tisa::paging::page(addr) {
        -1 => Register::Console(at(CONSOLE_BASE)),
        -2 => Register::Timer(at(TIMER_BASE)),
        -3 => Register::Power(at(POWER_BASE)),
        -4 => Register::Interrupt(at(INTERRUPT_BASE)),
        -5 => Register::Disk(at(DISK_BASE)),
        -6 => Register::Rtc(at(RTC_BASE)),
        -7 => Register::Screen(at(SCREEN_BASE)),
        -8 => Register::Pointer(at(POINTER_BASE)),
        -9 => Register::Network(at(NETWORK_BASE)),
        _ => return None,
    };
    let exists = match reg {
        Register::Console(o) => Console::<io::Empty, io::Sink>::has(o),
        Register::Timer(o) => Timer::has(o),
        Register::Power(o) => Power::has(o),
        Register::Interrupt(o) => InterruptController::has(o),
        Register::Disk(o) => Disk::has(o),
        Register::Rtc(o) => Rtc::has(o),
        Register::Screen(o) => Screen::has(o),
        Register::Pointer(o) => Pointer::has(o),
        Register::Network(o) => Network::has(o),
    };
    exists.then_some(reg)
}

/// The bus of the full platform: RAM and the nine devices (spec §9.7).
#[derive(Debug)]
pub struct Board<R, W> {
    /// The RAM.
    pub ram: Ram,
    /// The console.
    pub console: Console<R, W>,
    /// The timer.
    pub timer: Timer,
    /// The power controller.
    pub power: Power,
    /// The interrupt controller.
    pub interrupts: InterruptController,
    /// The disk.
    pub disk: Disk,
    /// The real-time clock.
    pub rtc: Rtc,
    /// The screen.
    pub screen: Screen,
    /// The pointer.
    pub pointer: Pointer,
    /// The network card.
    pub network: Network,
    /// How many harts there are.
    harts: u8,
    /// Whether the disk wrote RAM since the last instruction.
    dma: bool,
    /// Whether a device may have changed since the platform last looked:
    /// software used a register, or the host may have given something.
    /// Only then can the interrupts, an error or `EXIT` differ.
    touched: Cell<bool>,
}

impl<R: Input, W: Write> Board<R, W> {
    /// Whether `source` is pending.
    pub fn source_pending(&self, source: Source) -> bool {
        match source {
            Source::Console => self.console.pending(),
            Source::Disk => self.disk.pending(),
            Source::Pointer => self.pointer.pending(),
            Source::Screen => self.screen.pending(),
            Source::Network => self.network.pending(),
        }
    }

    /// `PENDING`: the sources that are pending (spec §9.8).
    pub fn pending(&self) -> Word {
        source_mask(Source::ALL.into_iter().filter(|&s| self.source_pending(s)))
    }

    /// The interrupt controller's output, which holds S external: some
    /// source is pending and enabled. Disabled sources are not asked, so
    /// that a console with input disabled does not read ahead.
    pub fn external(&self) -> bool {
        Source::ALL
            .into_iter()
            .any(|s| self.interrupts.enabled(s) && self.source_pending(s))
    }
}

/// Device registers are words, so tryte accesses reach RAM only (spec §9.8).
impl<R: Input, W: Write> Bus for Board<R, W> {
    #[inline]
    fn ram(&self) -> &Ram {
        &self.ram
    }

    #[inline]
    fn ram_mut(&mut self) -> &mut Ram {
        &mut self.ram
    }

    fn read(&self, addr: Word) -> Result<Tryte, Unbacked> {
        self.ram.read(addr)
    }

    fn write(&mut self, addr: Word, value: Tryte) -> Result<(), Unbacked> {
        self.ram.write(addr, value)
    }

    fn is_backed(&self, addr: Word) -> bool {
        self.ram.is_backed(addr)
    }

    fn is_word_backed(&self, addr: Word) -> bool {
        register(addr).is_some() || self.ram.is_word_backed(addr)
    }

    #[inline]
    fn read_trytes(&self, addr: Word) -> Result<Word, Unbacked> {
        self.ram.read_trytes(addr)
    }

    #[inline]
    fn read_word(&self, addr: Word) -> Result<Word, Unbacked> {
        match self.ram.read_word(addr) {
            Ok(word) => Ok(word),
            Err(_) => self.read_register(addr),
        }
    }

    #[inline]
    fn write_word(&mut self, addr: Word, value: Word) -> Result<(), Unbacked> {
        match self.ram.write_word(addr, value) {
            Ok(()) => Ok(()),
            Err(_) => self.write_register(addr, value),
        }
    }
}

impl<R: Input, W: Write> Board<R, W> {
    /// Finishes the disk's transfer if its time has come.
    #[inline]
    fn advance_disk(&mut self) {
        let now = self.timer.read(TIME);
        if self.disk.ticks_left(now) == Some(0) {
            self.dma |= self.disk.advance(now, &mut self.ram);
            self.touched.set(true);
        }
    }

    /// Reads the device register at `addr`, where there is no RAM.
    #[cold]
    fn read_register(&self, addr: Word) -> Result<Word, Unbacked> {
        self.touched.set(true);
        match register(addr) {
            Some(Register::Console(o)) => Ok(self.console.read(o)),
            Some(Register::Timer(o)) => Ok(self.timer.read(o)),
            Some(Register::Power(_)) => Ok(Word::ZERO),
            Some(Register::Interrupt(PENDING)) => Ok(self.pending()),
            Some(Register::Interrupt(ENABLE)) => Ok(self.interrupts.enable()),
            Some(Register::Interrupt(HARTS)) => Ok(Word::from(i32::from(self.harts))),
            Some(Register::Interrupt(o)) => Ok(self.interrupts.read_call(o)),
            Some(Register::Disk(o)) => Ok(self.disk.read(o)),
            Some(Register::Rtc(o)) => Ok(self.rtc.read(o)),
            Some(Register::Screen(o)) => Ok(self.screen.read(o)),
            Some(Register::Pointer(o)) => Ok(self.pointer.read(o)),
            Some(Register::Network(o)) => Ok(self.network.read(o)),
            None => Err(Unbacked(addr)),
        }
    }

    /// Writes the device register at `addr`, where there is no RAM.
    #[cold]
    fn write_register(&mut self, addr: Word, value: Word) -> Result<(), Unbacked> {
        self.touched.set(true);
        match register(addr) {
            Some(Register::Console(o)) => self.console.write(o, value),
            Some(Register::Timer(o)) => self.timer.write(o, value),
            Some(Register::Power(o)) => self.power.write(o, value),
            Some(Register::Interrupt(o)) => self.interrupts.write(o, value),
            Some(Register::Disk(o)) => {
                let now = self.timer.read(TIME);
                self.dma |= self.disk.write(o, value, now, &mut self.ram);
            }
            Some(Register::Rtc(_)) => {}
            Some(Register::Screen(o)) => {
                self.dma |= self.screen.write(o, value, &mut self.ram);
            }
            Some(Register::Pointer(o)) => self.pointer.write(o, value),
            Some(Register::Network(o)) => {
                self.dma |= self.network.write(o, value, &mut self.ram);
            }
            None => return Err(Unbacked(addr)),
        }
        Ok(())
    }
}

/// Lets `hart` take a ready interrupt or execute one instruction. Returns
/// why the machine stops, if it does, and whether it was an instruction.
#[inline]
fn one<R: Input, W: Write>(hart: &mut Hart, board: &mut Board<R, W>) -> (Option<Stop>, bool) {
    if let Some(interrupt) = hart.pending_interrupt() {
        let trap = Trap {
            cause: crate::trap::Cause::Interrupt(interrupt),
            pc: hart.pc(),
            word: None,
        };
        (deliver(hart, trap), false)
    } else {
        let result = hart.step(board);
        (result.err().and_then(|trap| deliver(hart, trap)), true)
    }
}

/// The full platform: its harts and its board.
#[derive(Debug)]
pub struct System<R, W> {
    /// Hart 0 is there from [`System::boot`] on, the others from
    /// [`System::set_harts`].
    harts: Vec<Hart>,
    /// Of several harts, which wait in a `WFI`.
    parked: [bool; MAX_HARTS],
    board: Board<R, W>,
    steps: u64,
    /// In real-time mode, when the machine started.
    realtime: Option<Instant>,
    /// Steps since `TIME` last looked at the host's clock.
    since_sync: u32,
    /// Steps since the pointer last took in its events.
    since_poll: u32,
    /// Whether the last step waited in a `WFI`.
    waited: bool,
    /// What [`System::advance`] counts.
    events: u64,
    /// The hart of the last of them.
    last: usize,
    /// The round that [`System::advance`] left in its middle.
    open: Option<Round>,
}

/// Where a round of several harts is.
#[derive(Clone, Copy, Debug)]
struct Round {
    /// How many instructions each may execute.
    turn: u32,
    /// Whose turn it is, and how many it has executed.
    hart: usize,
    done: u32,
    /// The most that one has executed.
    most: u32,
}

/// How many instructions a hart may execute in its turn, when there are
/// several (ADR-0112): 3⁵.
pub const TURN: u32 = 243;

/// How many steps run between two looks at the host's clock in real-time
/// mode.
const SYNC_STEPS: u32 = 256;

/// The longest a `WFI` waits in real-time mode, so that a machine that
/// waits with every interrupt disabled still makes progress.
const LONGEST_WAIT: Duration = Duration::from_millis(10);

impl<R: Input, W: Write> System<R, W> {
    /// Builds the platform, loads `firmware` and `kernel` and puts the
    /// machine in the reset state of spec §9.9. The console reads `input`
    /// and writes `output`.
    ///
    /// # Errors
    ///
    /// Returns a [`BootError`] if the RAM size is invalid or smaller than
    /// [`MIN_RAM_SIZE`], or an image does not fit its region.
    pub fn boot(
        config: Config,
        firmware: &Image,
        kernel: Option<&Image>,
        input: R,
        output: W,
    ) -> Result<Self, BootError> {
        let size = config.ram_size;
        let fits = i128::from(RAM_BASE) + size as i128 <= i128::from(Word::MAX);
        if size < MIN_RAM_SIZE || size % RAM_QUANTUM != 0 || !fits {
            return Err(BootError::RamSize(size));
        }
        let mut ram = Ram::new(RAM_BASE, size);
        let end = Word::new(ram.end()).expect("checked above");
        image::load_region(firmware, &mut ram, RAM_BASE, KERNEL_BASE)?;
        if let Some(kernel) = kernel {
            image::load_region(kernel, &mut ram, KERNEL_BASE, end)?;
        }
        let mut hart = Hart::new(firmware.entry);
        hart.regs
            .set(Reg::A1, kernel.map_or(Word::ZERO, |k| k.entry));
        hart.regs.set(Reg::A2, end);
        Ok(Self {
            harts: vec![hart],
            parked: [false; MAX_HARTS],
            board: Board {
                ram,
                console: Console::new(input, output),
                timer: Timer::new(),
                power: Power::default(),
                interrupts: InterruptController::default(),
                disk: Disk::none(),
                rtc: Rtc::default(),
                screen: Screen::default(),
                pointer: Pointer::default(),
                network: Network::default(),
                harts: 1,
                dma: false,
                touched: Cell::new(true),
            },
            steps: 0,
            realtime: None,
            since_sync: 0,
            since_poll: 0,
            waited: false,
            events: 0,
            last: 0,
            open: None,
        })
    }

    /// Gives the machine `n` harts, all in the reset state (spec §9.9). Only
    /// before it runs.
    ///
    /// # Panics
    ///
    /// Panics if `n` is not in 1 … [`MAX_HARTS`], or the machine has run.
    pub fn set_harts(&mut self, n: usize) {
        assert!((1..=MAX_HARTS).contains(&n), "a machine has 1 to 9 harts");
        assert_eq!(self.steps, 0, "the machine has run");
        self.harts.truncate(1);
        for i in 1..n as u8 {
            let mut hart = Hart::numbered(self.harts[0].pc(), i);
            hart.regs = self.harts[0].regs.clone();
            hart.regs.set(Reg::A0, Word::from(i32::from(i)));
            self.harts.push(hart);
        }
        self.board.harts = n as u8;
    }

    /// Turns real-time mode on or off. In it, `TIME` follows the host's
    /// clock at `FREQUENCY` ticks a second instead of counting instructions,
    /// and a `WFI` waits for real until an interrupt is ready. Runs no
    /// longer repeat exactly, so tests leave it off (spec §9.8, ADR-0046).
    pub fn set_realtime(&mut self, on: bool) {
        self.realtime = on.then(Instant::now);
    }

    /// The size that the console's `ROWS` and `COLUMNS` show. The host
    /// may set it at any time, from any thread (spec §9.8).
    #[must_use]
    pub fn window_size(&self) -> Arc<WindowSize> {
        self.board.console.window_size()
    }

    /// The ticks of the host's clock since `start`.
    fn host_ticks(start: Instant) -> Word {
        let nanos = start.elapsed().as_nanos();
        let ticks = nanos * u128::from(TVM_FREQUENCY.unsigned_abs()) / 1_000_000_000;
        let max = i128::from(Word::MAX.value());
        Word::new(i128::try_from(ticks).map_or(max, |t| t.min(max))).expect("within a word")
    }

    /// Waits for real after a `WFI`, until the timer or a source is pending,
    /// or for [`LONGEST_WAIT`].
    fn wait(&mut self, start: Instant) {
        self.board.touched.set(true);
        if self.harts.iter().any(Hart::interrupt_ready) {
            return; // since before the `WFI`
        }
        let limit = Instant::now() + LONGEST_WAIT;
        loop {
            self.board.pointer.poll();
            self.board.network.poll();
            self.board.timer.advance_to(Self::host_ticks(start));
            self.board.advance_disk();
            if self.timer_due() || self.board.external() {
                return;
            }
            let now = Instant::now();
            if now >= limit {
                return;
            }
            let mut nap = (limit - now).min(Duration::from_millis(1));
            if let Some(ticks) = self.board.disk.ticks_left(self.board.timer.read(TIME)) {
                // A tick is a microsecond.
                nap = nap.min(Duration::from_micros(ticks));
            }
            thread::sleep(nap);
        }
    }

    /// Whether the timer interrupt of some hart is pending.
    fn timer_due(&self) -> bool {
        (0..self.harts.len()).any(|i| self.board.timer.pending(i))
    }

    /// What the screen shows now: the framebuffer and the cursor
    /// (spec §9.8).
    #[must_use]
    pub fn picture(&self) -> Picture {
        self.board.screen.picture(&self.board.ram)
    }

    /// A sender through which another thread gives the pointer its events.
    /// The machine takes them in every few hundred instructions, and while
    /// a `WFI` waits.
    pub fn pointer_sender(&mut self) -> Sender<PointerEvent> {
        self.board.pointer.sender()
    }

    /// Queues a pointer event at once.
    pub fn push_pointer(&mut self, event: PointerEvent) {
        self.board.pointer.push(event);
        self.board.touched.set(true);
    }

    /// Attaches `disk` in place of the empty one (spec §9.8).
    pub fn attach_disk(&mut self, disk: Disk) {
        self.board.disk = disk;
        self.board.touched.set(true);
    }

    /// Puts `network` in place of the card without a cable (spec §9.8).
    pub fn attach_network(&mut self, network: Network) {
        self.board.network = network;
        self.board.touched.set(true);
    }

    /// Sets the real-time clock's `EPOCH`, the seconds since 1970 at
    /// reset, which [`System::boot`] leaves 0 so that runs repeat exactly
    /// (spec §9.8). The `tvm` command sets the host's time.
    pub fn set_epoch(&mut self, seconds: Word) {
        self.board.rtc = Rtc::new(seconds);
    }

    /// Hart 0.
    pub fn hart(&self) -> &Hart {
        &self.harts[0]
    }

    /// The harts, in the order of their numbers and of their turns.
    pub fn harts(&self) -> &[Hart] {
        &self.harts
    }

    /// The board: RAM and devices.
    pub const fn board(&self) -> &Board<R, W> {
        &self.board
    }

    /// Consumes the system and returns the console's output stream.
    pub fn into_output(self) -> W {
        self.board.console.into_output()
    }

    /// The number of instructions executed so far; with several harts, those of
    /// the one that executed most in each round, so that it goes as `TIME` does.
    pub const fn steps(&self) -> u64 {
        self.steps
    }

    /// Takes a ready interrupt or executes one instruction, then advances
    /// the timer by one tick (spec §9.8). With several harts, does a round.
    ///
    /// # Errors
    ///
    /// Returns a host I/O error from the console.
    pub fn step(&mut self) -> io::Result<Option<Stop>> {
        if self.harts.len() > 1 {
            return self.round(TURN, &mut { u64::MAX });
        }
        self.events += 1;
        self.board.advance_disk();
        let hart = &mut self.harts[0];
        if core::mem::take(&mut self.board.dma) {
            hart.clear_reservation();
        }
        let timer = self.board.timer.pending(0);
        hart.csrs.set_pending(Interrupt::MachineTimer, timer);
        let looked = self.board.touched.replace(false);
        if looked {
            let external = self.board.external();
            hart.csrs.set_external(external);
            let called = self.board.interrupts.called(0);
            hart.csrs.set_pending(Interrupt::MachineSoftware, called);
            if self.board.interrupts.enabled(Source::Console) && self.board.console.must_poll() {
                self.board.touched.set(true); // look again at the next step
            }
        }
        let (stop, executed) = one(hart, &mut self.board);
        self.steps += u64::from(executed);
        if core::mem::take(&mut self.board.dma) {
            hart.clear_reservation();
        }
        let waited = hart.take_wfi();
        self.waited = waited;
        self.poll_host(1);
        match self.realtime {
            None => self.board.timer.tick(),
            Some(start) => {
                self.since_sync += 1;
                if waited {
                    self.wait(start);
                } else if self.since_sync >= SYNC_STEPS {
                    self.since_sync = 0;
                    self.board.timer.advance_to(Self::host_ticks(start));
                }
            }
        }
        if !looked && !self.board.touched.get() {
            // No device changed, so there is no error and no new `EXIT`.
            if stop.is_some() {
                self.board.console.flush()?;
            }
            return Ok(stop);
        }
        self.outcome(stop)
    }

    /// Takes in what the host gave the pointer, the network card and the console, if `steps`
    /// more make it time to.
    fn poll_host(&mut self, steps: u32) {
        self.since_poll += steps;
        if self.since_poll >= SYNC_STEPS {
            self.since_poll = 0;
            let waits = |b: &Board<R, W>| (b.pointer.pending(), b.network.pending());
            let before = waits(&self.board);
            self.board.pointer.poll();
            self.board.network.poll();
            if waits(&self.board) != before || self.board.console.is_asynchronous() {
                self.board.touched.set(true);
            }
        }
    }

    /// What stops the machine, after a device may have changed: an error of
    /// the host, `EXIT`, or else `stop`.
    fn outcome(&mut self, stop: Option<Stop>) -> io::Result<Option<Stop>> {
        if let Some(e) = self.board.console.take_error() {
            return Err(e);
        }
        if let Some(e) = self.board.disk.take_error() {
            return Err(e);
        }
        let exit = self.board.power.exit();
        if exit.is_some() {
            self.board.touched.set(true); // every later step stops too
        }
        let stop = exit.map(Stop::Exit).or(stop);
        if stop.is_some() {
            self.board.console.flush()?;
        }
        Ok(stop)
    }

    /// Shows the harts what the devices say now: their interrupts.
    fn look(&mut self) {
        self.board.touched.set(false);
        for (i, hart) in self.harts.iter_mut().enumerate() {
            let timer = self.board.timer.pending(i);
            hart.csrs.set_pending(Interrupt::MachineTimer, timer);
            let called = self.board.interrupts.called(i);
            hart.csrs.set_pending(Interrupt::MachineSoftware, called);
        }
        // The sources are for hart 0 (spec §9.8).
        let external = self.board.external();
        self.harts[0].csrs.set_external(external);
    }

    /// One round of several harts (ADR-0112): each in turn executes up to
    /// `turn` instructions, or up to its `WFI`. `TIME` stands still meanwhile,
    /// and then moves by as many as the hart that executed most did. Stops in
    /// the middle, to go on at the next call, when `limit` events are over.
    fn round(&mut self, turn: u32, limit: &mut u64) -> io::Result<Option<Stop>> {
        let mut round = if let Some(round) = self.open.take() {
            round
        } else {
            if self.board.power.exit().is_some() {
                return self.outcome(None); // it has stopped for good
            }
            self.board.advance_disk();
            self.look();
            // What the others stored since its last turn may have been to the
            // word that it reserved (spec §8.11).
            self.harts[0].clear_reservation();
            Round {
                turn,
                hart: 0,
                done: 0,
                most: 0,
            }
        };
        while round.hart < self.harts.len() {
            let i = round.hart;
            while round.done < round.turn {
                if *limit == 0 {
                    self.open = Some(round);
                    return Ok(None);
                }
                if self.board.touched.get() {
                    self.look();
                }
                let hart = &mut self.harts[i];
                if self.parked[i] && !hart.interrupt_ready() {
                    break;
                }
                self.parked[i] = false;
                if hart.pending_interrupt().is_none() {
                    let left = u64::from(round.turn - round.done).min(*limit);
                    let done = hart.run_blocks(&mut self.board, left as u32);
                    if done > 0 {
                        self.last = i;
                    }
                    self.events += u64::from(done);
                    round.done += done;
                    *limit -= u64::from(done);
                    if u64::from(done) == left {
                        continue;
                    }
                }
                let (stop, _) = one(hart, &mut self.board);
                self.last = i;
                self.events += 1;
                round.done += 1;
                *limit -= 1;
                if core::mem::take(&mut self.board.dma) {
                    hart.clear_reservation();
                }
                self.parked[i] = hart.take_wfi();
                if stop.is_some() || self.board.touched.get() {
                    let stop = self.outcome(stop)?;
                    if stop.is_some() {
                        self.steps += u64::from(round.most.max(round.done));
                        return Ok(stop);
                    }
                }
            }
            round.most = round.most.max(round.done);
            round.done = 0;
            round.hart += 1;
            if let Some(next) = self.harts.get_mut(round.hart) {
                next.clear_reservation();
            }
        }
        // While all wait, the time goes on as if one did not.
        let waited = round.most == 0;
        if waited {
            self.events += 1;
            *limit = limit.saturating_sub(1);
        }
        let ticks = if waited { round.turn } else { round.most };
        self.steps += u64::from(ticks);
        self.waited = waited;
        self.poll_host(ticks);
        match self.realtime {
            None => self.board.timer.advance(ticks),
            Some(start) if waited => self.wait(start),
            Some(start) => self.board.timer.advance_to(Self::host_ticks(start)),
        }
        Ok(None)
    }

    /// Executes instructions in blocks (ADR-0056), as many as are certain
    /// to need nothing of [`System::step`]: no interrupt to take, no device
    /// to look at, no look at the host due. At most `limit`.
    fn run_blocks(&mut self, limit: u64) {
        if self.harts.len() > 1 {
            return; // a round does it
        }
        let hart = &mut self.harts[0];
        if self.board.touched.get() || hart.pending_interrupt().is_some() {
            return;
        }
        // The step after these polls the host.
        let mut budget = limit.min(u64::from(SYNC_STEPS - 1 - self.since_poll));
        // Once `mip` shows the timer's interrupt, only a write to `TIMECMP`
        // changes it. Until then, the step after these looks at the timer.
        let seen = hart.csrs.shows_pending(Interrupt::MachineTimer);
        if !seen && self.board.timer.pending(0) {
            return;
        }
        if self.realtime.is_some() {
            budget = budget.min(u64::from(SYNC_STEPS - 1 - self.since_sync));
        } else {
            if !seen {
                budget = budget.min(self.board.timer.ticks_left(0));
            }
            let now = self.board.timer.read(TIME);
            if let Some(ticks) = self.board.disk.ticks_left(now) {
                budget = budget.min(ticks);
            }
        }
        if budget == 0 {
            return;
        }
        let done = hart.run_blocks(&mut self.board, budget as u32);
        self.steps += u64::from(done);
        self.events += u64::from(done);
        self.since_poll += done;
        match self.realtime {
            None => self.board.timer.advance(done),
            Some(_) => self.since_sync += done,
        }
    }

    /// Runs until software writes `EXIT` or a trap cannot be taken, which
    /// it returns, or until the host's clock passes `deadline`, when it
    /// returns `None`. It looks at the clock every 1024 instructions and
    /// after each `WFI`, so that a host can show the screen between calls.
    ///
    /// # Errors
    ///
    /// Returns a host I/O error from the console.
    pub fn run_until(&mut self, deadline: Instant) -> io::Result<Option<Stop>> {
        let mut look = self.steps + 1024;
        loop {
            self.run_blocks(u64::MAX);
            if let Some(stop) = self.step()? {
                return Ok(Some(stop));
            }
            if self.steps < look && !self.waited {
                continue;
            }
            look = self.steps + 1024;
            if Instant::now() >= deadline {
                self.board.console.flush()?;
                return Ok(None);
            }
        }
    }

    /// How many events [`System::advance`] and the other ways to run have gone
    /// through: an instruction of a hart, an interrupt that it takes, or, when
    /// all of several harts wait, a round.
    pub const fn events(&self) -> u64 {
        self.events
    }

    /// The hart of the last event.
    pub const fn last_hart(&self) -> usize {
        self.last
    }

    /// Runs `count` events, or until the machine stops. Without real time, a
    /// machine goes through the same states however the events are divided into
    /// calls, so that a debugger can come back to any of them (ADR-0120).
    ///
    /// # Errors
    ///
    /// Returns a host I/O error from the console.
    pub fn advance(&mut self, count: u64) -> io::Result<Option<Stop>> {
        let mut left = count;
        while left > 0 {
            let stop = if self.harts.len() > 1 {
                self.round(TURN, &mut left)?
            } else {
                let before = self.events;
                // One is left for `step`.
                self.run_blocks(left - 1);
                let stop = self.step()?;
                left -= self.events - before;
                stop
            };
            if stop.is_some() {
                return Ok(stop);
            }
        }
        Ok(None)
    }

    /// Another machine in the same state, whose disk is kept in `storage`,
    /// which holds what that of this one does. It has no cable, and nobody
    /// moves its pointer.
    #[must_use]
    pub fn copy(&self, storage: Option<Box<dyn Storage>>) -> Self
    where
        R: Clone,
        W: Clone,
    {
        let b = &self.board;
        Self {
            harts: self.harts.clone(),
            parked: self.parked,
            board: Board {
                ram: b.ram.clone(),
                console: b.console.copy(),
                timer: b.timer,
                power: b.power,
                interrupts: b.interrupts,
                disk: b.disk.copy(storage),
                rtc: b.rtc,
                screen: b.screen.clone(),
                pointer: b.pointer.copy(),
                network: b.network.copy(),
                harts: b.harts,
                dma: b.dma,
                touched: b.touched.clone(),
            },
            realtime: None,
            ..*self
        }
    }

    /// Runs until software writes `EXIT`, a trap cannot be taken, or `limit`
    /// instructions have run.
    ///
    /// # Errors
    ///
    /// Returns a host I/O error from the console.
    pub fn run(&mut self, limit: Option<u64>) -> io::Result<Stop> {
        loop {
            if limit.is_some_and(|limit| self.steps >= limit) {
                self.board.console.flush()?;
                return Ok(Stop::StepLimit);
            }
            if self.harts.len() > 1 {
                let left = limit.map_or(u64::MAX, |limit| limit - self.steps);
                if let Some(stop) =
                    self.round(left.min(u64::from(TURN)) as u32, &mut { u64::MAX })?
                {
                    return Ok(stop);
                }
                continue;
            }
            // One instruction of the limit is left for `step`.
            self.run_blocks(limit.map_or(u64::MAX, |limit| limit - self.steps - 1));
            if let Some(stop) = self.step()? {
                return Ok(stop);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn w(v: i64) -> Word {
        Word::new(v.into()).unwrap()
    }

    #[test]
    fn registers_are_where_the_spec_puts_them() {
        assert_eq!(register(w(-2187)), Some(Register::Console(0)));
        assert_eq!(register(w(-2184)), Some(Register::Console(3)));
        assert_eq!(register(w(-2181)), Some(Register::Console(6)));
        assert_eq!(register(w(-2178)), Some(Register::Console(9)));
        assert_eq!(register(w(-2175)), None);
        assert_eq!(register(w(-4371)), Some(Register::Timer(3)));
        assert_eq!(register(w(-6561)), Some(Register::Power(0)));
        assert_eq!(register(w(-6558)), None);
        assert_eq!(register(w(-8745)), Some(Register::Interrupt(3)));
        assert_eq!(register(w(-8742)), Some(Register::Interrupt(6)));
        // CALL of hart 8, and nothing after it.
        assert_eq!(register(w(-8715)), Some(Register::Interrupt(33)));
        assert_eq!(register(w(-8712)), None);
        assert_eq!(register(w(-4347)), Some(Register::Timer(27)));
        assert_eq!(register(w(-4344)), None);
        assert_eq!(register(w(-10923)), Some(Register::Disk(12)));
        assert_eq!(register(w(-10920)), None);
        assert_eq!(register(w(-13122)), Some(Register::Rtc(0)));
        assert_eq!(register(w(-13119)), Some(Register::Rtc(3)));
        assert_eq!(register(w(-13116)), None);
        assert_eq!(register(w(-15309)), Some(Register::Screen(0)));
        assert_eq!(register(w(-15285)), Some(Register::Screen(24)));
        assert_eq!(register(w(-15282)), None);
        assert_eq!(register(w(-17496)), Some(Register::Pointer(0)));
        assert_eq!(register(w(-17481)), Some(Register::Pointer(15)));
        assert_eq!(register(w(-17478)), None);
        assert_eq!(register(w(0)), None);
    }

    fn image(text: &str) -> Image {
        text.parse().unwrap()
    }

    #[test]
    fn the_clock_gives_its_epoch_and_frequency() {
        let fw = image("TRIUNE-IMAGE 1\nentry 0h1000\nsegment 0h1000\nw 0h91\n");
        let config = Config {
            ram_size: MIN_RAM_SIZE,
        };
        let mut system = System::boot(config, &fw, None, io::empty(), io::sink()).unwrap();
        assert_eq!(system.board().read_word(RTC_BASE), Ok(Word::ZERO));
        system.set_epoch(w(1_765_324_800));
        assert_eq!(system.board().read_word(RTC_BASE), Ok(w(1_765_324_800)));
        assert_eq!(system.board().read_word(w(-13119)), Ok(w(1_000_000)));
    }

    #[test]
    fn images_must_fit_their_regions() {
        let fw = image("TRIUNE-IMAGE 1\nentry 0h1000\nsegment 0h1000\nw 0h91\n");
        let kernel = image("TRIUNE-IMAGE 1\nentry 0h2000\nsegment 0h2000\nw 0h91\n");
        let boot = |fw: &Image, k: Option<&Image>, size| {
            System::boot(Config { ram_size: size }, fw, k, io::empty(), io::sink()).map(|_| ())
        };
        assert_eq!(boot(&fw, Some(&kernel), MIN_RAM_SIZE), Ok(()));
        assert_eq!(
            boot(&fw, None, RAM_QUANTUM),
            Err(BootError::RamSize(RAM_QUANTUM))
        );
        assert!(boot(&kernel, None, MIN_RAM_SIZE).is_err());
        assert!(boot(&fw, Some(&fw), MIN_RAM_SIZE).is_err());
    }

    #[test]
    fn reset_state() {
        let fw = image("TRIUNE-IMAGE 1\nentry 0h1000\nsegment 0h1000\nw 0h91\n");
        let kernel = image("TRIUNE-IMAGE 1\nentry 0h2003\nsegment 0h2000\nw 0 0h91\n");
        let config = Config {
            ram_size: MIN_RAM_SIZE,
        };
        let system = System::boot(config, &fw, Some(&kernel), io::empty(), io::sink()).unwrap();
        let regs = &system.hart().regs;
        assert_eq!(system.hart().pc(), w(19683));
        assert_eq!(regs.get(Reg::A0), Word::ZERO);
        assert_eq!(regs.get(Reg::A1), w(39369));
        assert_eq!(regs.get(Reg::A2), w(59049));
        assert_eq!(regs.get(Reg::SP), Word::ZERO);
    }

    #[test]
    fn the_screen_and_the_pointer_are_on_the_bus() {
        let fw = image("TRIUNE-IMAGE 1\nentry 0h1000\nsegment 0h1000\nw 0h91\n");
        let config = Config {
            ram_size: 50 * RAM_QUANTUM,
        };
        let mut system = System::boot(config, &fw, None, io::empty(), io::sink()).unwrap();
        let reg = |base: Word, offset: i64| w(base.value() + offset);
        let board = &mut system.board;
        assert_eq!(board.read_word(SCREEN_BASE), Ok(w(1024)));
        assert_eq!(board.read_word(reg(SCREEN_BASE, 3)), Ok(w(768)));
        // A list at 0h2000 (= 39366) fills the framebuffer's first pixel,
        // at 0h3000 (= 59049), with white: 9841.
        for (i, v) in [3, 0, 0, 1, 1, 9841, 27, 0].into_iter().enumerate() {
            board.ram.write_word(w(39366 + 3 * i as i64), w(v)).unwrap();
        }
        board.write_word(reg(SCREEN_BASE, 6), w(59049)).unwrap();
        board.write_word(reg(SCREEN_BASE, 9), w(39366)).unwrap();
        board.write_word(reg(SCREEN_BASE, 12), w(1)).unwrap();
        assert_eq!(board.read_word(reg(SCREEN_BASE, 15)), Ok(w(1)));
        assert!(
            core::mem::take(&mut board.dma),
            "a list ends the reservation"
        );
        // Source 4, and source 1, since the console's input has ended:
        // 0t10010 (= 84).
        assert_eq!(board.pending(), w(84));
        assert_eq!(system.picture().to_rgb()[0], 0x00FF_FFFF);
        system.push_pointer(PointerEvent::Move { x: 3, y: 4 });
        let board = &mut system.board;
        // Sources 1, 3 and 4: 0t11010 (= 111).
        assert_eq!(board.pending(), w(111));
        assert_eq!(board.read_word(reg(POINTER_BASE, 3)), Ok(w(3)));
        board.write_word(reg(POINTER_BASE, 15), Word::ZERO).unwrap();
        board.write_word(reg(SCREEN_BASE, 15), Word::ZERO).unwrap();
        assert_eq!(board.pending(), w(3));
    }

    #[test]
    fn the_network_card_joins_two_machines() {
        use crate::network::{Hub, Network};
        let fw = image("TRIUNE-IMAGE 1\nentry 0h1000\nsegment 0h1000\nw 0h41\n");
        let config = Config {
            ram_size: MIN_RAM_SIZE,
        };
        let hub = Hub::new();
        let machine = |station| {
            let mut m = System::boot(config, &fw, None, io::empty(), io::sink()).unwrap();
            m.attach_network(Network::new(station, hub.cable()));
            m
        };
        let reg = |offset: i64| w(NETWORK_BASE.value() + offset);
        let (mut a, mut b) = (machine(1), machine(2));
        assert_eq!(a.board().read_word(reg(0)), Ok(w(1)));
        assert_eq!(b.board().read_word(reg(0)), Ok(w(2)));
        assert_eq!(b.board().read_word(reg(3)), Ok(w(1)));
        // 14 octets, 0 to 13, from 0h2000 (= 39366).
        for (i, t) in a
            .board
            .ram
            .range_mut(w(39366), 14)
            .unwrap()
            .iter_mut()
            .enumerate()
        {
            *t = Tryte::new(i as i128).unwrap();
        }
        a.board.write_word(reg(6), w(39366)).unwrap();
        a.board.write_word(reg(9), w(14)).unwrap();
        // The card takes in frames when the machine looks at its host.
        assert_eq!(b.board().read_word(reg(15)), Ok(Word::ZERO));
        b.run(Some(u64::from(SYNC_STEPS))).unwrap();
        assert_eq!(b.board().read_word(reg(15)), Ok(w(14)));
        // Source 5, and source 1, since the console's input has ended:
        // 0t100010 (= 246).
        assert_eq!(b.board.pending(), w(246));
        b.board.write_word(reg(12), w(39400)).unwrap();
        b.board.write_word(reg(15), w(1)).unwrap();
        let last = b.board.ram.range_mut(w(39413), 1).unwrap()[0];
        assert_eq!(last.value(), 13);
        assert_eq!(b.board.pending(), w(3));
        // The sender does not hear itself.
        a.run(Some(u64::from(SYNC_STEPS))).unwrap();
        assert_eq!(a.board().read_word(reg(15)), Ok(Word::ZERO));
    }

    #[test]
    fn the_console_shows_the_host_window_size() {
        let fw = image("TRIUNE-IMAGE 1\nentry 0h1000\nsegment 0h1000\nw 0h91\n");
        let config = Config {
            ram_size: MIN_RAM_SIZE,
        };
        let system = System::boot(config, &fw, None, io::empty(), io::sink()).unwrap();
        assert_eq!(system.board().read_word(w(-2181)), Ok(Word::ZERO));
        system.window_size().set(30, 100);
        assert_eq!(system.board().read_word(w(-2181)), Ok(w(30)));
        assert_eq!(system.board().read_word(w(-2178)), Ok(w(100)));
    }

    #[test]
    fn in_real_time_the_timer_follows_the_host_clock() {
        // JAL zero, 0 (`0h41`) loops forever.
        let fw = image("TRIUNE-IMAGE 1\nentry 0h1000\nsegment 0h1000\nw 0h41\n");
        let config = Config {
            ram_size: MIN_RAM_SIZE,
        };
        let time = |s: &System<io::Empty, io::Sink>| s.board().read_word(TIMER_BASE).unwrap();
        let mut counted = System::boot(config, &fw, None, io::empty(), io::sink()).unwrap();
        counted.run(Some(1000)).unwrap();
        assert_eq!(time(&counted), w(1000));

        let mut real = System::boot(config, &fw, None, io::empty(), io::sink()).unwrap();
        real.set_realtime(true);
        let start = Instant::now();
        thread::sleep(Duration::from_millis(20));
        real.run(Some(u64::from(SYNC_STEPS))).unwrap();
        let ticks = time(&real).value();
        let elapsed = i64::try_from(start.elapsed().as_micros()).unwrap();
        assert!(
            (20_000..=elapsed).contains(&ticks),
            "{ticks} ticks in {elapsed} µs"
        );
    }
}
