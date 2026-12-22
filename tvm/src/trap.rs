//! Exceptions (spec §5.10, §6.10 and §8.9) and their codes (spec §7.4).

use core::fmt;

use tisa::notation::Hept;
use tisa::privileged::{Csr, Interrupt, Mode, cause};
use tisa::{DecodeError, Opcode, Tryte, Word};

/// Why a valid instruction is not allowed in the current mode (spec §7.2,
/// §7.8). It raises *illegal-instruction*.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Forbidden {
    /// The CSR needs a more privileged mode.
    Csr(Csr, Mode),
    /// A write to a read-only CSR.
    ReadOnly(Csr),
    /// The instruction needs a more privileged mode.
    Instruction(Opcode, Mode),
    /// The instruction needs the registers of real numbers, which are off.
    Reals(Opcode),
}

impl fmt::Display for Forbidden {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match *self {
            Self::Csr(csr, mode) => write!(f, "CSR {csr} is not accessible in mode {mode}"),
            Self::ReadOnly(csr) => write!(f, "CSR {csr} is read-only"),
            Self::Instruction(op, mode) => {
                write!(f, "{} is not allowed in mode {mode}", op.mnemonic())
            }
            Self::Reals(op) => write!(f, "{} needs mstatus.FS on", op.mnemonic()),
        }
    }
}

/// Why an instruction raised an exception, with the detail TVM reports.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Cause {
    /// An unassigned opcode, a non-zero unused field or a reserved `fn` value.
    IllegalInstruction(DecodeError),
    /// A valid instruction that the current mode may not execute.
    Forbidden(Forbidden),
    /// `JALR` to a target that is not a multiple of 3.
    InstructionAddressMisaligned {
        /// The misaligned target.
        target: Word,
    },
    /// A word load from an address that is not a multiple of 3.
    LoadAddressMisaligned {
        /// The effective address.
        addr: Word,
    },
    /// A word store to an address that is not a multiple of 3.
    StoreAddressMisaligned {
        /// The effective address.
        addr: Word,
    },
    /// Fetching an instruction from an unbacked address.
    InstructionAccessFault {
        /// The first unbacked address.
        addr: Word,
    },
    /// A load from an unbacked address.
    LoadAccessFault {
        /// The first unbacked address.
        addr: Word,
    },
    /// A store to an unbacked address.
    StoreAccessFault {
        /// The first unbacked address.
        addr: Word,
    },
    /// `DIV` or `REM` by zero.
    IntegerDivideByZero,
    /// `ECALL`.
    EnvironmentCall,
    /// `EBREAK`.
    Breakpoint,
    /// An octet load read a tryte outside 0 … 255 (extension "B").
    InvalidOctet {
        /// The address of the offending tryte.
        addr: Word,
        /// Its value.
        value: Tryte,
    },
    /// A fetch whose translation failed (spec §8.9).
    InstructionPageFault {
        /// The virtual address.
        addr: Word,
    },
    /// A load or `LR.W` whose translation failed.
    LoadPageFault {
        /// The virtual address.
        addr: Word,
    },
    /// A store or `SC.W` whose translation failed.
    StorePageFault {
        /// The virtual address.
        addr: Word,
    },
    /// Not an exception: an interrupt that the minimal environment could not
    /// deliver because the trap vector is 0 (spec §9.4).
    Interrupt(Interrupt),
}

impl Cause {
    /// The exception's name as written in the specification.
    #[must_use]
    pub const fn name(&self) -> &'static str {
        match self {
            Self::IllegalInstruction(_) | Self::Forbidden(_) => "illegal-instruction",
            Self::InstructionAddressMisaligned { .. } => "instruction-address-misaligned",
            Self::LoadAddressMisaligned { .. } => "load-address-misaligned",
            Self::StoreAddressMisaligned { .. } => "store-address-misaligned",
            Self::InstructionAccessFault { .. } => "instruction-access-fault",
            Self::LoadAccessFault { .. } => "load-access-fault",
            Self::StoreAccessFault { .. } => "store-access-fault",
            Self::IntegerDivideByZero => "integer-divide-by-zero",
            Self::EnvironmentCall => "environment-call",
            Self::Breakpoint => "breakpoint",
            Self::InvalidOctet { .. } => "invalid-octet",
            Self::InstructionPageFault { .. } => "instruction-page-fault",
            Self::LoadPageFault { .. } => "load-page-fault",
            Self::StorePageFault { .. } => "store-page-fault",
            Self::Interrupt(_) => "interrupt",
        }
    }

    /// The code written to `xcause` (spec §7.4). An `ECALL`'s code depends
    /// on the mode it was executed in.
    #[must_use]
    pub const fn code(&self, mode: Mode) -> i64 {
        match self {
            Self::IllegalInstruction(_) | Self::Forbidden(_) => cause::ILLEGAL_INSTRUCTION,
            Self::InstructionAddressMisaligned { .. } => cause::INSTRUCTION_ADDRESS_MISALIGNED,
            Self::LoadAddressMisaligned { .. } => cause::LOAD_ADDRESS_MISALIGNED,
            Self::StoreAddressMisaligned { .. } => cause::STORE_ADDRESS_MISALIGNED,
            Self::InstructionAccessFault { .. } => cause::INSTRUCTION_ACCESS_FAULT,
            Self::LoadAccessFault { .. } => cause::LOAD_ACCESS_FAULT,
            Self::StoreAccessFault { .. } => cause::STORE_ACCESS_FAULT,
            Self::IntegerDivideByZero => cause::INTEGER_DIVIDE_BY_ZERO,
            Self::EnvironmentCall => cause::ENVIRONMENT_CALL_FROM_U + 1 + mode as i64,
            Self::Breakpoint => cause::BREAKPOINT,
            Self::InvalidOctet { .. } => cause::INVALID_OCTET,
            Self::InstructionPageFault { .. } => cause::INSTRUCTION_PAGE_FAULT,
            Self::LoadPageFault { .. } => cause::LOAD_PAGE_FAULT,
            Self::StorePageFault { .. } => cause::STORE_PAGE_FAULT,
            Self::Interrupt(i) => i.cause(),
        }
    }
}

/// Formats an address as `0h… (= decimal)`.
pub(crate) struct Addr(pub Word);

impl fmt::Display for Addr {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{} (= {})", Hept(self.0.into()), self.0)
    }
}

impl fmt::Display for Cause {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.name())?;
        match *self {
            Self::IllegalInstruction(e) => write!(f, ": {e}"),
            Self::Forbidden(e) => write!(f, ": {e}"),
            Self::Interrupt(i) => write!(f, " {} (cause {})", i.number(), i.cause()),
            Self::InstructionAddressMisaligned { target } => write!(f, ": target {}", Addr(target)),
            Self::LoadAddressMisaligned { addr }
            | Self::StoreAddressMisaligned { addr }
            | Self::InstructionAccessFault { addr }
            | Self::LoadAccessFault { addr }
            | Self::StoreAccessFault { addr }
            | Self::InstructionPageFault { addr }
            | Self::LoadPageFault { addr }
            | Self::StorePageFault { addr } => write!(f, ": address {}", Addr(addr)),
            Self::InvalidOctet { addr, value } => {
                write!(f, ": tryte {value} at address {}", Addr(addr))
            }
            Self::IntegerDivideByZero | Self::EnvironmentCall | Self::Breakpoint => Ok(()),
        }
    }
}

/// An exception together with where it happened: what spec §5.10 requires
/// an implementation to report.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Trap {
    /// What happened.
    pub cause: Cause,
    /// The address of the instruction that raised it.
    pub pc: Word,
    /// The instruction word, unless the fetch itself failed.
    pub word: Option<Word>,
}

impl Trap {
    /// The value written to `xtval` (spec §7.4).
    #[must_use]
    pub fn tval(&self) -> Word {
        match self.cause {
            Cause::IllegalInstruction(_) | Cause::Forbidden(_) => self.word.unwrap_or(Word::ZERO),
            Cause::InstructionAddressMisaligned { target } => target,
            Cause::LoadAddressMisaligned { addr }
            | Cause::StoreAddressMisaligned { addr }
            | Cause::InstructionAccessFault { addr }
            | Cause::LoadAccessFault { addr }
            | Cause::StoreAccessFault { addr }
            | Cause::InstructionPageFault { addr }
            | Cause::LoadPageFault { addr }
            | Cause::StorePageFault { addr }
            | Cause::InvalidOctet { addr, .. } => addr,
            Cause::IntegerDivideByZero
            | Cause::EnvironmentCall
            | Cause::Breakpoint
            | Cause::Interrupt(_) => Word::ZERO,
        }
    }
}

impl fmt::Display for Trap {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{} at pc {}", self.cause, Addr(self.pc))?;
        if let Some(word) = self.word {
            write!(f, ", instruction {}", Addr(word))?;
            if let Ok(inst) = tisa::Instruction::decode(word) {
                write!(f, " ({inst})")?;
            }
        }
        Ok(())
    }
}

impl std::error::Error for Trap {}
