//! # TISA: the TRIUNE instruction set architecture
//!
//! This crate is the executable form of the TISA specification (`spec/` in
//! the repository). It has no state and no I/O: it defines values, the
//! instruction encoding and the semantics of every computation, so that the
//! emulator (`tvm`), the assembler (`tas`) and any other tool share one
//! definition of the architecture.
//!
//! | Module | Specification |
//! |--------|---------------|
//! | [`ternary`] | chapter 1: trits, trytes, words, wrapping |
//! | [`notation`] | §1.4: `0t`, `0h` and decimal literals |
//! | [`reg`] | chapter 2: registers and ABI names |
//! | [`opcode`] | §5.2 and §6.4: the opcode map |
//! | [`instruction`], [`codec`] | chapter 4: formats, encoding, strict decoding |
//! | [`semantics`] | chapters 5 and 6: what each computation produces |
//! | [`real`] | chapter 13: real numbers in balanced ternary |
//! | [`privileged`] | chapter 7: modes, control and status registers, trap codes |
//! | [`paging`] | chapter 8: pages, page tables and address translation |
//! | [`image`] | §9.5: the `TRIUNE-IMAGE 1` text format |
//! | [`object`] | chapter 12: the `TRIUNE-OBJECT 1` text format and relocations |
//! | [`exec`] | §12.6: TRIUNE executables, the programs Triune OS loads |
//!
//! ```
//! use tisa::{Instruction, Word};
//!
//! // `0hZ55Z1` is `ADDI a0, a0, −1` (spec §5.12).
//! let word: Word = "0hZ55Z1".parse().unwrap();
//! let inst = Instruction::decode(word).unwrap();
//! assert_eq!(inst.to_string(), "ADDI a0, a0, -1");
//! assert_eq!(inst.encode(), word);
//! ```

pub mod codec;
pub mod exec;
pub mod image;
pub mod instruction;
pub mod map;
pub mod notation;
pub mod object;
pub mod opcode;
pub mod paging;
pub mod privileged;
pub mod real;
pub mod reg;
pub mod semantics;
pub mod ternary;

pub use codec::DecodeError;
pub use instruction::Instruction;
pub use opcode::Opcode;
pub use reg::{FReg, Reg};
pub use ternary::{Trit, Tryte, Word};
