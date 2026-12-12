//! The full platform (spec §9.6 to §9.9): one hart, RAM, a console, a
//! timer, a power controller, an interrupt controller and a disk, started
//! from firmware and an optional kernel.
//!
//! [`Board`] is the bus: it sends each physical address to RAM or to a
//! device. [`System`] wires the hart to it, keeps the M timer interrupt and
//! S external in step with the devices, and stops when software writes the
//! power controller's `EXIT`.

use std::io::{self, Write};
use std::sync::Arc;
use std::thread;
use std::time::{Duration, Instant};

use tisa::privileged::Interrupt;
use tisa::{Reg, Tryte, Word};

use crate::bus::{Bus, Ram, Unbacked};
use crate::device::{
    Console, Disk, Input, InterruptController, Offset, PENDING, Power, Rtc, Source, TVM_FREQUENCY,
    Timer, WindowSize, source_mask,
};
use crate::hart::Hart;
use crate::image::{self, Image};
use crate::machine::{BootError, Config, RAM_BASE, RAM_QUANTUM, Stop, deliver};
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
        _ => return None,
    };
    let exists = match reg {
        Register::Console(o) => Console::<io::Empty, io::Sink>::has(o),
        Register::Timer(o) => Timer::has(o),
        Register::Power(o) => Power::has(o),
        Register::Interrupt(o) => InterruptController::has(o),
        Register::Disk(o) => Disk::has(o),
        Register::Rtc(o) => Rtc::has(o),
    };
    exists.then_some(reg)
}

/// The bus of the full platform: RAM and the six devices (spec §9.7).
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
    /// Whether the disk wrote RAM since the last instruction.
    dma: bool,
}

impl<R: Input, W: Write> Board<R, W> {
    /// Whether `source` is pending.
    pub fn source_pending(&self, source: Source) -> bool {
        match source {
            Source::Console => self.console.pending(),
            Source::Disk => self.disk.pending(),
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

    fn read_word(&self, addr: Word) -> Result<Word, Unbacked> {
        match register(addr) {
            Some(Register::Console(o)) => Ok(self.console.read(o)),
            Some(Register::Timer(o)) => Ok(self.timer.read(o)),
            Some(Register::Power(_)) => Ok(Word::ZERO),
            Some(Register::Interrupt(PENDING)) => Ok(self.pending()),
            Some(Register::Interrupt(_)) => Ok(self.interrupts.enable()),
            Some(Register::Disk(o)) => Ok(self.disk.read(o)),
            Some(Register::Rtc(o)) => Ok(self.rtc.read(o)),
            None => self.ram.read_word(addr),
        }
    }

    fn write_word(&mut self, addr: Word, value: Word) -> Result<(), Unbacked> {
        match register(addr) {
            Some(Register::Console(o)) => self.console.write(o, value),
            Some(Register::Timer(o)) => self.timer.write(o, value),
            Some(Register::Power(o)) => self.power.write(o, value),
            Some(Register::Interrupt(o)) => self.interrupts.write(o, value),
            Some(Register::Disk(o)) => self.dma |= self.disk.write(o, value, &mut self.ram),
            Some(Register::Rtc(_)) => {}
            None => return self.ram.write_word(addr, value),
        }
        Ok(())
    }
}

/// The full platform: a hart and its board.
#[derive(Debug)]
pub struct System<R, W> {
    hart: Hart,
    board: Board<R, W>,
    steps: u64,
    /// In real-time mode, when the machine started.
    realtime: Option<Instant>,
    /// Steps since `TIME` last looked at the host's clock.
    since_sync: u32,
}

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
            hart,
            board: Board {
                ram,
                console: Console::new(input, output),
                timer: Timer::new(),
                power: Power::default(),
                interrupts: InterruptController::default(),
                disk: Disk::none(),
                rtc: Rtc::default(),
                dma: false,
            },
            steps: 0,
            realtime: None,
            since_sync: 0,
        })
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
        let limit = Instant::now() + LONGEST_WAIT;
        loop {
            self.board.timer.advance_to(Self::host_ticks(start));
            if self.board.timer.pending() || self.board.external() {
                return;
            }
            let now = Instant::now();
            if now >= limit {
                return;
            }
            thread::sleep((limit - now).min(Duration::from_millis(1)));
        }
    }

    /// Attaches `disk` in place of the empty one (spec §9.8).
    pub fn attach_disk(&mut self, disk: Disk) {
        self.board.disk = disk;
    }

    /// Sets the real-time clock's `EPOCH`, the seconds since 1970 at
    /// reset, which [`System::boot`] leaves 0 so that runs repeat exactly
    /// (spec §9.8). The `tvm` command sets the host's time.
    pub fn set_epoch(&mut self, seconds: Word) {
        self.board.rtc = Rtc::new(seconds);
    }

    /// The hart.
    pub const fn hart(&self) -> &Hart {
        &self.hart
    }

    /// The board: RAM and devices.
    pub const fn board(&self) -> &Board<R, W> {
        &self.board
    }

    /// Consumes the system and returns the console's output stream.
    pub fn into_output(self) -> W {
        self.board.console.into_output()
    }

    /// The number of instructions executed so far.
    pub const fn steps(&self) -> u64 {
        self.steps
    }

    /// Takes a ready interrupt or executes one instruction, then advances
    /// the timer by one tick (spec §9.8).
    ///
    /// # Errors
    ///
    /// Returns a host I/O error from the console.
    pub fn step(&mut self) -> io::Result<Option<Stop>> {
        let timer = self.board.timer.pending();
        self.hart.csrs.set_pending(Interrupt::MachineTimer, timer);
        let external = self.board.external();
        self.hart.csrs.set_external(external);
        let stop = if let Some(interrupt) = self.hart.pending_interrupt() {
            let trap = Trap {
                cause: crate::trap::Cause::Interrupt(interrupt),
                pc: self.hart.pc(),
                word: None,
            };
            deliver(&mut self.hart, trap)
        } else {
            let result = self.hart.step(&mut self.board);
            self.steps += 1;
            result.err().and_then(|trap| deliver(&mut self.hart, trap))
        };
        if core::mem::take(&mut self.board.dma) {
            self.hart.clear_reservation();
        }
        let waited = self.hart.take_wfi();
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
        if let Some(e) = self.board.console.take_error() {
            return Err(e);
        }
        if let Some(e) = self.board.disk.take_error() {
            return Err(e);
        }
        let stop = self.board.power.exit().map(Stop::Exit).or(stop);
        if stop.is_some() {
            self.board.console.flush()?;
        }
        Ok(stop)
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
        assert_eq!(register(w(-8742)), None);
        assert_eq!(register(w(-10923)), Some(Register::Disk(12)));
        assert_eq!(register(w(-10920)), None);
        assert_eq!(register(w(-13122)), Some(Register::Rtc(0)));
        assert_eq!(register(w(-13119)), Some(Register::Rtc(3)));
        assert_eq!(register(w(-13116)), None);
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
