//! The full platform (spec §9.6 to §9.9): one hart, RAM, a console, a timer
//! and a power controller, started from firmware and an optional kernel.
//!
//! [`Board`] is the bus: it sends each physical address to RAM or to a
//! device. [`System`] wires the hart to it, keeps the M timer interrupt in
//! step with the timer, and stops when software writes the power
//! controller's `EXIT`.

use std::io::{self, Read, Write};

use tisa::privileged::Interrupt;
use tisa::{Reg, Tryte, Word};

use crate::bus::{Bus, Ram, Unbacked};
use crate::device::{Console, Offset, Power, Timer};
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
}

/// The device register at `addr`, if one is there.
fn register(addr: Word) -> Option<Register> {
    let at = |base: Word| addr.value() - base.value();
    let reg = match tisa::paging::page(addr) {
        -1 => Register::Console(at(CONSOLE_BASE)),
        -2 => Register::Timer(at(TIMER_BASE)),
        -3 => Register::Power(at(POWER_BASE)),
        _ => return None,
    };
    let exists = match reg {
        Register::Console(o) => Console::<io::Empty, io::Sink>::has(o),
        Register::Timer(o) => Timer::has(o),
        Register::Power(o) => Power::has(o),
    };
    exists.then_some(reg)
}

/// The bus of the full platform: RAM and the three devices (spec §9.7).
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
}

/// Device registers are words, so tryte accesses reach RAM only (spec §9.8).
impl<R: Read, W: Write> Bus for Board<R, W> {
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
            None => self.ram.read_word(addr),
        }
    }

    fn write_word(&mut self, addr: Word, value: Word) -> Result<(), Unbacked> {
        match register(addr) {
            Some(Register::Console(o)) => self.console.write(o, value),
            Some(Register::Timer(o)) => self.timer.write(o, value),
            Some(Register::Power(o)) => self.power.write(o, value),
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
}

impl<R: Read, W: Write> System<R, W> {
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
            },
            steps: 0,
        })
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
        self.board.timer.tick();
        if let Some(e) = self.board.console.take_error() {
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
        assert_eq!(register(w(-2181)), None);
        assert_eq!(register(w(-4371)), Some(Register::Timer(3)));
        assert_eq!(register(w(-6561)), Some(Register::Power(0)));
        assert_eq!(register(w(-6558)), None);
        assert_eq!(register(w(0)), None);
    }

    fn image(text: &str) -> Image {
        text.parse().unwrap()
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
}
