//! # TAS: the TRIUNE assembler
//!
//! Translates the assembly language of spec chapter 10 into a
//! `TRIUNE-IMAGE 1` program image (spec §9.5), and back.
//!
//! | Module | Role |
//! |--------|------|
//! | [`syntax`] | tokens and the structure of one line (§10.1–§10.4) |
//! | [`assembler`] | the two passes: labels, pseudo-instructions, encoding (§10.3–§10.8) |
//! | [`disasm`] | images back to source that reassembles to the same image |
//!
//! Encoding itself comes from the [`tisa`] crate, which TVM uses too, so the
//! assembler and the emulator cannot disagree about an instruction.
//!
//! ```
//! let source = "_start: LI a0, 42\n        LI a5, 1\n        ECALL\n";
//! let program = tas::assemble(source).unwrap();
//! assert_eq!(program.items[0].instruction.unwrap().to_string(), "ADDI a0, zero, 42");
//! ```

pub mod assembler;
pub mod disasm;
pub mod syntax;

pub use assembler::{Assembly, Diagnostic, assemble};
pub use disasm::disassemble;
