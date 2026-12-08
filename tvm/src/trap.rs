//! Exceptions (spec §5.10 and §6.10).

use core::fmt;

use tisa::notation::Hept;
use tisa::{DecodeError, Tryte, Word};

/// Why an instruction raised an exception, with the detail TVM reports.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Cause {
    /// An unassigned opcode, a non-zero unused field or a reserved `fn` value.
    IllegalInstruction(DecodeError),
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
}

impl Cause {
    /// The exception's name as written in the specification.
    #[must_use]
    pub const fn name(&self) -> &'static str {
        match self {
            Self::IllegalInstruction(_) => "illegal-instruction",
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
            Self::InstructionAddressMisaligned { target } => write!(f, ": target {}", Addr(target)),
            Self::LoadAddressMisaligned { addr }
            | Self::StoreAddressMisaligned { addr }
            | Self::InstructionAccessFault { addr }
            | Self::LoadAccessFault { addr }
            | Self::StoreAccessFault { addr } => write!(f, ": address {}", Addr(addr)),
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
