//! # TAS: the TRIUNE assembler
//!
//! Translates the assembly language of spec chapter 10 into a TRIUNE object
//! (spec chapter 12) or a `TRIUNE-IMAGE 1` program image (spec §9.5), and
//! images back into assembly.
//!
//! | Module | Role |
//! |--------|------|
//! | [`source`] | macros and inclusion (§10.8) |
//! | [`syntax`] | tokens, expressions and the structure of one line (§10.1–§10.4) |
//! | [`assembler`] | the two passes: sections, labels, pseudo-instructions, encoding, relocations (§10.3–§10.9) |
//! | [`disasm`] | images back to source that reassembles to the same image |
//!
//! An image is the program's object linked alone by [`tld`], so a one-file
//! program and a linked one are laid out by the same code.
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
pub mod source;
pub mod syntax;

pub use assembler::{
    Assembly, Diagnostic, ORIGIN, assemble, assemble_at, assemble_in, assemble_object,
    assemble_object_debug,
};
pub use disasm::disassemble;
