//! The machine of the minimal environment (spec chapter 9): one hart, RAM
//! and an environment, wired together and reset from an image.

use core::fmt;
use std::io;

use tisa::privileged::Mode;
use tisa::{Reg, Word};

use crate::bus::Ram;
use crate::env::{Control, Environment};
use crate::hart::Hart;
use crate::image::{Image, LoadError};
use crate::trap::{Cause, Trap};

/// The first address of RAM: `0h1000` = 3⁹ (spec §9.2).
pub const RAM_BASE: Word = Word::new(19_683).expect("RAM base");
/// RAM sizes are multiples of 3⁹ trytes (spec §9.2).
pub const RAM_QUANTUM: usize = 19_683;
/// The default RAM size, 3¹⁵ trytes (spec §9.2).
pub const DEFAULT_RAM_SIZE: usize = 14_348_907;

/// How to build a machine.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Config {
    /// RAM size in trytes: a positive multiple of 3⁹.
    pub ram_size: usize,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            ram_size: DEFAULT_RAM_SIZE,
        }
    }
}

/// Why a machine could not be built.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BootError {
    /// The RAM size is not a positive multiple of 3⁹, or RAM would not fit
    /// the address space.
    RamSize(usize),
    /// The image does not fit the machine.
    Load(LoadError),
}

impl fmt::Display for BootError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::RamSize(size) => {
                write!(
                    f,
                    "RAM size {size} is not a positive multiple of {RAM_QUANTUM} that fits the address space"
                )
            }
            Self::Load(e) => e.fmt(f),
        }
    }
}

impl std::error::Error for BootError {}

impl From<LoadError> for BootError {
    fn from(e: LoadError) -> Self {
        Self::Load(e)
    }
}

/// Why the machine stopped.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Stop {
    /// The program called `exit` with this status.
    Exit(u8),
    /// A trap that could not be taken because its trap vector is 0: any
    /// exception other than a serviced *environment-call*, while the
    /// program has not set up a handler (spec §9.4).
    Trap(Trap),
    /// The step limit given to [`Machine::run`] was reached.
    StepLimit,
}

/// Takes a trap on `hart`, or stops if the trap vector it would use is 0
/// (spec §9.4, §9.9).
pub(crate) fn deliver(hart: &mut Hart, trap: Trap) -> Option<Stop> {
    let target = hart.trap_target(&trap);
    if hart.trap_vector(target) == Word::ZERO {
        Some(Stop::Trap(trap))
    } else {
        hart.take_trap(&trap);
        None
    }
}

/// One hart, its RAM and its environment.
#[derive(Debug)]
pub struct Machine<E> {
    hart: Hart,
    ram: Ram,
    env: E,
    steps: u64,
}

impl<E: Environment> Machine<E> {
    /// Builds a machine, loads `image` and puts it in the reset state of spec §9.3.
    ///
    /// # Errors
    ///
    /// Returns a [`BootError`] if the configuration or the image is invalid.
    pub fn boot(config: Config, image: &Image, env: E) -> Result<Self, BootError> {
        let size = config.ram_size;
        let fits = i128::from(RAM_BASE) + size as i128 <= i128::from(Word::MAX);
        if size == 0 || size % RAM_QUANTUM != 0 || !fits {
            return Err(BootError::RamSize(size));
        }
        let mut ram = Ram::new(RAM_BASE, size);
        crate::image::load(image, &mut ram)?;
        let mut hart = Hart::new(image.entry);
        // sp is the first address above RAM; the stack grows down from it.
        hart.regs
            .set(Reg::SP, Word::new(ram.end()).expect("checked above"));
        Ok(Self {
            hart,
            ram,
            env,
            steps: 0,
        })
    }

    /// The hart.
    pub const fn hart(&self) -> &Hart {
        &self.hart
    }

    /// The RAM.
    pub const fn ram(&self) -> &Ram {
        &self.ram
    }

    /// The environment.
    pub const fn env(&self) -> &E {
        &self.env
    }

    /// Consumes the machine and returns its environment.
    pub fn into_env(self) -> E {
        self.env
    }

    /// The number of instructions executed so far, including serviced `ECALL`s.
    pub const fn steps(&self) -> u64 {
        self.steps
    }

    /// Executes one instruction, servicing an `ECALL` from M through the
    /// environment and taking every other trap as spec §9.4 describes. A
    /// ready interrupt is taken first, in place of the instruction.
    ///
    /// # Errors
    ///
    /// Returns a host I/O error raised by the environment.
    pub fn step(&mut self) -> io::Result<Option<Stop>> {
        if let Some(interrupt) = self.hart.pending_interrupt() {
            let trap = Trap {
                cause: Cause::Interrupt(interrupt),
                pc: self.hart.pc(),
                word: None,
            };
            return Ok(self.deliver(trap));
        }
        let result = self.hart.step(&mut self.ram);
        self.steps += 1;
        match result {
            Ok(()) => Ok(None),
            Err(Trap {
                cause: Cause::EnvironmentCall,
                ..
            }) if self.hart.mode() == Mode::Machine => {
                match self.env.ecall(&mut self.hart.regs, &mut self.ram)? {
                    Control::Continue => {
                        self.hart.skip();
                        Ok(None)
                    }
                    Control::Exit(status) => Ok(Some(Stop::Exit(status))),
                }
            }
            Err(trap) => Ok(self.deliver(trap)),
        }
    }

    /// Takes a trap, or stops if the trap vector it would use is 0 (spec §9.4).
    fn deliver(&mut self, trap: Trap) -> Option<Stop> {
        deliver(&mut self.hart, trap)
    }

    /// Runs until the program exits, traps, or executes `limit` instructions.
    ///
    /// # Errors
    ///
    /// Returns a host I/O error raised by the environment.
    pub fn run(&mut self, limit: Option<u64>) -> io::Result<Stop> {
        loop {
            if limit.is_some_and(|limit| self.steps >= limit) {
                return Ok(Stop::StepLimit);
            }
            // Only `step` can change what interrupts depend on, so in blocks
            // none is taken if none is now.
            if self.hart.pending_interrupt().is_none() {
                let left = limit.map_or(u64::MAX, |limit| limit - self.steps);
                let budget = u32::try_from(left).unwrap_or(u32::MAX);
                let done = self.hart.run_blocks(&mut self.ram, budget);
                self.steps += u64::from(done);
                if u64::from(done) == left {
                    continue;
                }
            }
            if let Some(stop) = self.step()? {
                return Ok(stop);
            }
        }
    }
}
