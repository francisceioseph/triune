//! The disassembler: turns an image back into assembly source.
//!
//! The output reassembles to an image with the same memory contents: every
//! segment goes to `.text`, placed with `.org` at its offset from the start
//! of RAM, so gaps between segments come back as zeros, which is what RAM
//! holds anyway (spec §9.3). Branch and jump targets are printed as offsets
//! in instructions, which the assembler reads back as offsets (spec §10.4).
//! Trytes that do not decode as an instruction at an aligned address are
//! printed as `.tryte` data.

use std::fmt::Write as _;

use tisa::image::Image;
use tisa::notation::Hept;
use tisa::{Instruction, Word};

use crate::assembler::ORIGIN;

/// Disassembles `image` into source text.
#[must_use]
pub fn disassemble(image: &Image, source_name: &str) -> String {
    let mut out = String::new();
    writeln!(out, "; Disassembled by tas from {source_name}.").unwrap();
    writeln!(out, "        .entry  {}", Hept(image.entry.into())).unwrap();
    for segment in &image.segments {
        let offset = segment.start.value() - ORIGIN;
        writeln!(
            out,
            "\n        .org    {offset:<24}; {}",
            Hept(segment.start.into())
        )
        .unwrap();
        let mut i = 0;
        while i < segment.data.len() {
            let addr = segment.start.wrapping_add(i as i64);
            let decoded = segment
                .data
                .get(i..i + Word::TRYTES)
                .filter(|_| addr.is_aligned())
                .and_then(|t| Instruction::decode(Word::from_trytes([t[0], t[1], t[2]])).ok());
            if let Some(inst) = decoded {
                writeln!(
                    out,
                    "        {:<32}; {}",
                    inst.to_string(),
                    Hept(addr.into())
                )
                .unwrap();
                i += Word::TRYTES;
            } else {
                writeln!(
                    out,
                    "        .tryte  {:<24}; {}",
                    segment.data[i].to_string(),
                    Hept(addr.into())
                )
                .unwrap();
                i += 1;
            }
        }
    }
    out
}
