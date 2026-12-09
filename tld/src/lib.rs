//! # TLD: the TRIUNE linker
//!
//! Combines TRIUNE objects (spec chapter 12) into a `TRIUNE-IMAGE 1` program
//! image (spec §9.5). [`link`] does it in four steps, each a function:
//!
//! | Step | Function | Spec |
//! |------|----------|------|
//! | place every section | [`layout`] | §12.4, *Layout* |
//! | find every global symbol | [`globals`] | §12.4, *Symbols* |
//! | fill in relocated fields | [`tisa::object::apply`] | §12.3 |
//! | choose the entry point and write the segments | [`link`] | §12.4, *Entry point*, *Output* |
//!
//! [`link_exec`] writes a TRIUNE executable for Triune OS instead (spec
//! §12.6), with `.data` on a page of its own.
//!
//! ```
//! use tisa::object::Object;
//! use tld::{Input, link};
//!
//! let text = "TRIUNE-OBJECT 1\nsection .text 3 3\nw 0h91\nsymbol _start local .text 0\nentry .text 0\n";
//! let input = Input { name: "a.tob".into(), object: Object::parse(text).unwrap() };
//! let linked = link(&[input]).unwrap();
//! assert_eq!(linked.image.entry.value(), 19_683);
//! ```

use core::fmt;
use std::collections::HashMap;

use tisa::exec::{Executable, PAGE};
use tisa::image::{Image, Segment};
use tisa::notation::Hept;
use tisa::object::{Binding, Entry, MAX_ALIGN, Object, SectionName, SymbolValue, Target, apply};
use tisa::{Tryte, Word};

/// Where `.text` starts by default: the first address of RAM, `0h1000`
/// (spec §12.4).
pub const ORIGIN: i128 = 19_683;

/// An object to link, with the name used in error messages.
#[derive(Clone, Debug)]
pub struct Input {
    /// The file name, or another label for the object.
    pub name: String,
    /// The object.
    pub object: Object,
}

/// A linking error.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LinkError {
    /// The object the error is about, if it is about one.
    pub file: Option<String>,
    /// What is wrong.
    pub message: String,
}

impl fmt::Display for LinkError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match &self.file {
            Some(file) => write!(f, "{file}: {}", self.message),
            None => f.write_str(&self.message),
        }
    }
}

impl std::error::Error for LinkError {}

/// The address of every section of every input, in input order.
pub type Bases = Vec<HashMap<SectionName, i128>>;

/// A linked program.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Linked {
    /// The program image.
    pub image: Image,
    /// Where each input's sections were placed.
    pub bases: Bases,
}

const fn round_up(v: i128, align: i128) -> i128 {
    (v + align - 1).div_euclid(align) * align
}

/// Places every section (spec §12.4): `.text` at [`ORIGIN`], each later
/// output section at a multiple of 24, and the inputs' sections in order,
/// each at a multiple of its alignment.
///
/// Returns the bases and the first address after `.bss`.
#[must_use]
pub fn layout(inputs: &[Input]) -> (Bases, i128) {
    layout_at(inputs, ORIGIN)
}

/// As [`layout`], with `.text` starting at the first multiple of its
/// alignment at or after `origin`.
#[must_use]
pub fn layout_at(inputs: &[Input], origin: i128) -> (Bases, i128) {
    let (bases, _, cursor) = place(inputs, origin, false);
    (bases, cursor)
}

/// Where the segments of an executable begin and end.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Ends {
    /// The end of the last section placed before `.data`: the end of the
    /// text segment.
    pub text: i128,
    /// The start of the data segment, a multiple of a page.
    pub data_base: i128,
    /// The end of the last section placed from there up to `.data`
    /// included, or `data_base`: the end of the initialized part.
    pub data: i128,
    /// The end of the last section placed, or `data_base`: the end of the
    /// data segment. Past it, a layout may round up; this does not.
    pub end: i128,
}

/// As [`layout_at`], for an executable (spec §12.6): `.data` starts on
/// the first page at or after the end of `.rodata`.
#[must_use]
pub fn layout_exec(inputs: &[Input], origin: i128) -> (Bases, Ends) {
    let (bases, ends, _) = place(inputs, origin, true);
    (bases, ends)
}

/// Places every section, with `.data` on a new page if `exec`. Returns the
/// bases, the segments' ends and the cursor after the last section.
fn place(inputs: &[Input], origin: i128, exec: bool) -> (Bases, Ends, i128) {
    let mut bases: Bases = vec![HashMap::new(); inputs.len()];
    let mut cursor = origin;
    let mut last = origin;
    let mut ends = Ends {
        text: origin,
        data_base: origin,
        data: origin,
        end: origin,
    };
    for name in SectionName::ALL {
        if name == SectionName::Data {
            ends.text = last;
            if exec {
                cursor = round_up(cursor, PAGE.into());
            }
            ends.data_base = cursor;
            last = cursor;
        }
        if name != SectionName::Text {
            cursor = round_up(cursor, MAX_ALIGN.into());
        }
        for (input, base) in inputs.iter().zip(&mut bases) {
            if let Some(s) = input.object.section(name) {
                let at = round_up(cursor, s.align.into());
                base.insert(name, at);
                cursor = at + s.size as i128;
                last = cursor;
            }
        }
        if name == SectionName::Data {
            ends.data = last;
        }
    }
    ends.end = last;
    (bases, ends, cursor)
}

/// The address of a symbol defined by `input`, placed at `base`.
fn address(value: SymbolValue, base: &HashMap<SectionName, i128>) -> i128 {
    match value {
        SymbolValue::Section(s, offset) => base[&s] + offset as i128,
        SymbolValue::Abs(v) => v,
    }
}

/// Every global symbol with its address and the input that defines it
/// (spec §12.4). A symbol defined twice is reported and kept once.
pub fn globals(
    inputs: &[Input],
    bases: &Bases,
    errors: &mut Vec<LinkError>,
) -> HashMap<String, (i128, usize)> {
    let mut table: HashMap<String, (i128, usize)> = HashMap::new();
    for (i, input) in inputs.iter().enumerate() {
        for sym in &input.object.symbols {
            if sym.binding != Binding::Global {
                continue;
            }
            let addr = address(sym.value, &bases[i]);
            if let Some(&(_, first)) = table.get(&sym.name) {
                errors.push(LinkError {
                    file: Some(input.name.clone()),
                    message: format!(
                        "symbol {:?} is also defined in {}",
                        sym.name, inputs[first].name
                    ),
                });
            } else {
                table.insert(sym.name.clone(), (addr, i));
            }
        }
    }
    table
}

/// The address of a target as seen from input `i`.
fn resolve(
    target: &Target,
    i: usize,
    inputs: &[Input],
    bases: &Bases,
    globals: &HashMap<String, (i128, usize)>,
) -> Result<i128, String> {
    match target {
        Target::Section(s) => Ok(bases[i][s]),
        Target::Symbol(name) => {
            if let Some(sym) = inputs[i].object.symbols.iter().find(|s| &s.name == name) {
                return Ok(address(sym.value, &bases[i]));
            }
            globals
                .get(name)
                .map(|&(addr, _)| addr)
                .ok_or_else(|| format!("undefined symbol {name:?}"))
        }
    }
}

/// Links objects into a program image (spec §12.4).
///
/// # Errors
///
/// Returns every error found: symbols defined twice or never, relocated
/// values that do not fit, and a missing, repeated or misaligned entry point.
pub fn link(inputs: &[Input]) -> Result<Linked, Vec<LinkError>> {
    link_at(inputs, ORIGIN)
}

/// As [`link`], with `.text` starting at `origin` instead of [`ORIGIN`]
/// (spec §12.4), for a kernel of the full platform, for example.
///
/// # Errors
///
/// As [`link`].
pub fn link_at(inputs: &[Input], origin: i128) -> Result<Linked, Vec<LinkError>> {
    let (bases, end) = layout_at(inputs, origin);
    finish(inputs, bases, end)
}

/// Links objects into a TRIUNE executable for Triune OS (spec §12.6), with
/// `.text` at `origin`, which must be a multiple of a page.
///
/// # Errors
///
/// As [`link`], and if `origin` is not a multiple of a page or the result
/// breaks a rule of §12.6.
pub fn link_exec(inputs: &[Input], origin: i128) -> Result<Executable, Vec<LinkError>> {
    let error = |message: String| {
        vec![LinkError {
            file: None,
            message,
        }]
    };
    if origin % i128::from(PAGE) != 0 {
        return Err(error(format!(
            "the origin {} of an executable must be a multiple of {PAGE}",
            Hept(origin)
        )));
    }
    let (bases, ends) = layout_exec(inputs, origin);
    let linked = finish(inputs, bases, ends.end)?;
    let mut text = vec![Tryte::ZERO; (ends.text - origin) as usize];
    let mut data = vec![Tryte::ZERO; (ends.data - ends.data_base) as usize];
    for segment in &linked.image.segments {
        let start = i128::from(segment.start);
        let (memory, base) = if start < ends.data_base {
            (&mut text, origin)
        } else {
            (&mut data, ends.data_base)
        };
        let at = (start - base) as usize;
        memory[at..at + segment.data.len()].copy_from_slice(&segment.data);
    }
    let word = |v: i128| Word::new(v).expect("checked against the address space");
    let exec = Executable {
        entry: linked.image.entry,
        text_base: word(origin),
        text,
        data_base: word(ends.data_base),
        data,
        bss_size: (ends.end - ends.data) as u64,
    };
    exec.check().map_err(|e| error(e.to_string()))?;
    Ok(exec)
}

/// Resolves symbols, applies relocations and writes the image of a layout.
fn finish(inputs: &[Input], bases: Bases, end: i128) -> Result<Linked, Vec<LinkError>> {
    let mut errors = Vec::new();
    if end - 1 > i128::from(Word::MAX) {
        errors.push(LinkError {
            file: None,
            message: "the program runs past the end of the address space".to_owned(),
        });
        return Err(errors);
    }
    let globals = globals(inputs, &bases, &mut errors);

    // Every undefined external symbol, reported once per object.
    for input in inputs {
        for name in &input.object.externs {
            if !globals.contains_key(name) {
                errors.push(LinkError {
                    file: Some(input.name.clone()),
                    message: format!("undefined symbol {name:?}"),
                });
            }
        }
    }

    // Contents, padded to their sizes, then relocated.
    let mut contents: Vec<HashMap<SectionName, Vec<Tryte>>> = Vec::new();
    for (i, input) in inputs.iter().enumerate() {
        let mut sections = HashMap::new();
        for s in &input.object.sections {
            if s.name == SectionName::Bss {
                continue;
            }
            let mut data = s.data.clone();
            data.resize(s.size, Tryte::ZERO);
            sections.insert(s.name, data);
        }
        for r in &input.object.relocs {
            let Ok(target) = resolve(&r.target, i, inputs, &bases, &globals) else {
                continue; // reported above as an undefined symbol
            };
            let p = bases[i][&r.section] + r.offset as i128;
            let data = sections
                .get_mut(&r.section)
                .expect("checked by Object::check");
            let field = &mut data[r.offset..r.offset + r.kind.size()];
            if let Err(message) = apply(r.kind, field, target + r.addend, p) {
                errors.push(LinkError {
                    file: Some(input.name.clone()),
                    message: format!(
                        "{} relocation at {} {} (address {}) to {}: {message}",
                        r.kind,
                        r.section,
                        r.offset,
                        Hept(p),
                        r.target
                    ),
                });
            }
        }
        contents.push(sections);
    }

    let entry = entry_point(inputs, &bases, &globals).map_err(|message| {
        errors.push(LinkError {
            file: None,
            message,
        });
    });

    if !errors.is_empty() {
        return Err(errors);
    }
    let entry = entry.expect("no errors");

    let mut segments: Vec<Segment> = Vec::new();
    for name in &SectionName::ALL[..3] {
        for (i, sections) in contents.iter_mut().enumerate() {
            let Some(data) = sections.remove(name) else {
                continue;
            };
            if data.is_empty() {
                continue;
            }
            let start = bases[i][name];
            match segments.last_mut() {
                Some(s) if i128::from(s.start) + s.data.len() as i128 == start => {
                    s.data.extend(data);
                }
                _ => segments.push(Segment {
                    start: Word::new(start).expect("checked against the address space"),
                    data,
                }),
            }
        }
    }
    Ok(Linked {
        image: Image { entry, segments },
        bases,
    })
}

/// The one entry point of the program (spec §12.4).
fn entry_point(
    inputs: &[Input],
    bases: &Bases,
    globals: &HashMap<String, (i128, usize)>,
) -> Result<Word, String> {
    let with_entry: Vec<usize> = (0..inputs.len())
        .filter(|&i| inputs[i].object.entry.is_some())
        .collect();
    let i = match with_entry[..] {
        [i] => i,
        [] => return Err("no entry point: no object has .entry or _start".to_owned()),
        [..] => {
            let names: Vec<&str> = with_entry
                .iter()
                .map(|&i| inputs[i].name.as_str())
                .collect();
            return Err(format!(
                "more than one entry point, in {}",
                names.join(", ")
            ));
        }
    };
    let addr = match inputs[i].object.entry.as_ref().expect("filtered") {
        Entry::Abs(v) => *v,
        Entry::Target(t, addend) => resolve(t, i, inputs, bases, globals)? + addend,
    };
    Word::new(addr)
        .filter(|w| w.is_aligned())
        .ok_or_else(|| format!("the entry point {} is not a multiple of 3", Hept(addr)))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn input(name: &str, text: &str) -> Input {
        Input {
            name: name.into(),
            object: Object::parse(&format!("TRIUNE-OBJECT 1\n{text}"))
                .unwrap_or_else(|e| panic!("{name}: {e}")),
        }
    }

    /// The example of spec §12.6.
    #[test]
    fn an_executable_puts_data_on_its_own_page() {
        let a = input(
            "a",
            "section .text 30 3\nw 0h91\nsymbol _start local .text 0\nentry .text 0\n\
             section .rodata 10 3\nt 7\nsection .data 6 3\nt 5\nsection .bss 100 3",
        );
        let e = link_exec(&[a], ORIGIN).unwrap();
        assert_eq!(e.text_base.value(), 19_683);
        assert_eq!(e.text.len(), 55, ".text ends at 19 713, .rodata at 19 738");
        assert_eq!(e.text[45].value(), 7, ".rodata starts at 19 728");
        assert_eq!(e.data_base.value(), 21_870);
        assert_eq!(
            e.data.len(),
            24,
            ".data starts at 21 888 and ends at 21 894"
        );
        assert_eq!(e.data[18].value(), 5);
        assert_eq!(e.bss_size, 118, ".bss starts at 21 912 and ends at 22 012");
        assert_eq!(Executable::from_octets(&e.to_octets()), Ok(e));
    }

    #[test]
    fn an_executable_without_data_has_an_empty_data_segment() {
        let a = input(
            "a",
            "section .text 3 3\nw 0h91\nsymbol _start local .text 0\nentry .text 0",
        );
        let e = link_exec(&[a], ORIGIN).unwrap();
        assert_eq!(e.text.len(), 3);
        assert_eq!(e.data_base.value(), 21_870);
        assert_eq!(e.data, []);
        assert_eq!(e.bss_size, 0);
    }

    #[test]
    fn an_executable_needs_a_page_aligned_origin() {
        let a = input(
            "a",
            "section .text 3 3\nw 0h91\nsymbol _start local .text 0\nentry .text 0",
        );
        let errors = link_exec(core::slice::from_ref(&a), ORIGIN + 3).unwrap_err();
        assert!(errors[0].message.contains("multiple of 2187"), "{errors:?}");
        let errors = link_exec(&[a], 0).unwrap_err();
        assert!(errors[0].message.contains("page 0"), "{errors:?}");
    }

    /// Relocations see the executable's layout: a word in .data holds the
    /// address of a symbol in .data, on the new page.
    #[test]
    fn relocations_use_the_executable_layout() {
        let a = input(
            "a",
            "section .text 3 3\nw 0h91\nsymbol _start local .text 0\nentry .text 0\n\
             section .data 6 3\nsymbol v local .data 3\nreloc .data 0 word v 0",
        );
        let e = link_exec(&[a], ORIGIN).unwrap();
        // .data starts at 21 888, so v is at 21 891, written least significant
        // tryte first: 21 891 = 19 683 + 2208.
        let v: Vec<i16> = e.data[18..21].iter().map(|t| t.value()).collect();
        assert_eq!(v, [2208, 1, 0]);
    }

    #[test]
    fn layout_follows_section_order_and_alignment() {
        let a = input(
            "a",
            "section .text 4 1\nsection .data 5 8\nsection .bss 2 1",
        );
        let b = input("b", "section .text 6 3\nsection .data 1 1");
        let (bases, end) = layout(&[a, b]);
        assert_eq!(bases[0][&SectionName::Text], 19_683);
        // 19 683 + 4 = 19 687, rounded up to a multiple of 3.
        assert_eq!(bases[1][&SectionName::Text], 19_689);
        // .data starts at the first multiple of 24 at or after 19 695.
        assert_eq!(bases[0][&SectionName::Data], 19_704);
        assert_eq!(bases[1][&SectionName::Data], 19_709);
        assert_eq!(bases[0][&SectionName::Bss], 19_728);
        assert_eq!(end, 19_730);
    }

    #[test]
    fn resolves_symbols_across_objects() {
        let main = input(
            "main",
            "section .text 3 3\nw 0h41\nsymbol _start local .text 0\nextern f\nreloc .text 0 jal f 0\nentry .text 0",
        );
        let lib = input(
            "lib",
            "section .text 3 3\nw 0h1042\nsymbol f global .text 0\nsection .data 3 1\nsymbol v global .data 0\nreloc .data 0 word f 0",
        );
        let linked = link(&[main, lib]).unwrap();
        let s = &linked.image.segments;
        let word = |d: &[Tryte]| Word::from_trytes([d[0], d[1], d[2]]);
        // f directly follows the JAL.
        let jal = tisa::Instruction::decode(word(&s[0].data)).unwrap();
        assert_eq!(jal.to_string(), "JAL zero, +1");
        assert_eq!(s[1].start.value(), 19_704);
        assert_eq!(word(&s[1].data).value(), 19_686);
    }

    #[test]
    fn reports_link_errors() {
        let one = "section .text 3 3\nw 0h91\nsymbol x global .text 0\nentry .text 0";
        let msgs = |inputs: &[Input]| -> Vec<String> {
            link(inputs)
                .unwrap_err()
                .iter()
                .map(ToString::to_string)
                .collect()
        };
        assert_eq!(
            msgs(&[input("a", one), input("b", one)]),
            [
                "b: symbol \"x\" is also defined in a",
                "more than one entry point, in a, b"
            ]
        );
        assert_eq!(
            msgs(&[input(
                "a",
                "section .text 3 3\nextern y\nreloc .text 0 word y 0"
            )]),
            [
                "a: undefined symbol \"y\"",
                "no entry point: no object has .entry or _start"
            ]
        );
    }
}
