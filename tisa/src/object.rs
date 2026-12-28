//! TRIUNE objects (spec chapter 12): the `TRIUNE-OBJECT 1` text format and
//! the relocation kinds.
//!
//! This module reads and writes objects and applies one relocation to its
//! field. Laying out sections and resolving symbols is the linker's job, in
//! `tld`.

use core::fmt;
use std::collections::HashSet;
use std::fmt::Write as _;

use crate::instruction::{Imm, Instruction};
use crate::notation::{Hept, parse_int};
use crate::ternary::{Tryte, Word, split, wrap};

/// The first line of every object.
pub const HEADER: &str = "TRIUNE-OBJECT 1";

/// The largest alignment of a section: every alignment divides it (spec §12.2).
pub const MAX_ALIGN: u32 = 24;

/// The kind of a section, one of four (spec §12.1).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum SectionKind {
    /// Code.
    Text,
    /// Constant data.
    Rodata,
    /// Initialized data.
    Data,
    /// Data that starts as zeros; it has no contents.
    Bss,
}

impl SectionKind {
    /// Every kind, in the order the linker places them (spec §12.4).
    pub const ALL: [Self; 4] = [Self::Text, Self::Rodata, Self::Data, Self::Bss];

    /// The name as written, with its dot.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Text => ".text",
            Self::Rodata => ".rodata",
            Self::Data => ".data",
            Self::Bss => ".bss",
        }
    }

    /// The kind a plain name denotes, such as `.text`.
    #[must_use]
    pub fn parse(name: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|s| s.as_str() == name)
    }
}

impl fmt::Display for SectionKind {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

/// The name of a section (spec §12.1): a kind, and a suffix that is empty
/// or spelled like a label, as in `.text.main`.
#[derive(Clone, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct SectionName {
    /// The kind.
    pub kind: SectionKind,
    /// The suffix, without its dot; empty for the plain name of the kind.
    pub suffix: String,
}

impl SectionName {
    /// `.text`.
    pub const TEXT: Self = Self::plain(SectionKind::Text);
    /// `.rodata`.
    pub const RODATA: Self = Self::plain(SectionKind::Rodata);
    /// `.data`.
    pub const DATA: Self = Self::plain(SectionKind::Data);
    /// `.bss`.
    pub const BSS: Self = Self::plain(SectionKind::Bss);

    /// The plain name of a kind, such as `.text`.
    #[must_use]
    pub const fn plain(kind: SectionKind) -> Self {
        Self {
            kind,
            suffix: String::new(),
        }
    }

    /// The section a name denotes: a kind, optionally followed by `.` and
    /// a suffix spelled like a label.
    #[must_use]
    pub fn parse(name: &str) -> Option<Self> {
        let (kind, suffix) = match name.get(1..).and_then(|rest| rest.find('.')) {
            Some(dot) => (&name[..=dot], &name[dot + 2..]),
            None => (name, ""),
        };
        let kind = SectionKind::parse(kind)?;
        if kind.as_str().len() < name.len() && !is_label(suffix) {
            return None;
        }
        Some(Self {
            kind,
            suffix: suffix.to_owned(),
        })
    }
}

impl From<SectionKind> for SectionName {
    fn from(kind: SectionKind) -> Self {
        Self::plain(kind)
    }
}

impl fmt::Display for SectionName {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.kind.as_str())?;
        if !self.suffix.is_empty() {
            write!(f, ".{}", self.suffix)?;
        }
        Ok(())
    }
}

/// Whether `s` is spelled like a label (spec §10.2): a letter or `_`,
/// followed by letters, digits and `_`.
fn is_label(s: &str) -> bool {
    let mut chars = s.chars();
    chars
        .next()
        .is_some_and(|c| c.is_ascii_alphabetic() || c == '_')
        && chars.all(|c| c.is_ascii_alphanumeric() || c == '_')
}

/// A section of an object.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Section {
    /// Which section.
    pub name: SectionName,
    /// The size in trytes.
    pub size: usize,
    /// The alignment: a divisor of 24.
    pub align: u32,
    /// The contents; trytes past their end, up to `size`, are zeros.
    pub data: Vec<Tryte>,
}

/// Whether other objects see a symbol.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Binding {
    /// Seen only by its own object.
    Local,
    /// Seen by every object.
    Global,
}

/// What a symbol stands for.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SymbolValue {
    /// An offset in a section of the object.
    Section(SectionName, usize),
    /// A number (a constant defined by `.equ`).
    Abs(i128),
}

/// A symbol the object defines.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Symbol {
    /// Its name.
    pub name: String,
    /// Local or global.
    pub binding: Binding,
    /// Its value.
    pub value: SymbolValue,
}

/// What a relocation or an entry point refers to.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum Target {
    /// A symbol, by name: local or global in this object, or external.
    Symbol(String),
    /// The start of a section of this object.
    Section(SectionName),
}

impl fmt::Display for Target {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Symbol(name) => f.write_str(name),
            Self::Section(s) => write!(f, "{s}"),
        }
    }
}

/// The relocation kinds of spec §12.3.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum RelocKind {
    /// A word: S.
    Word,
    /// 4 octets: S modulo 2³².
    O32,
    /// 8 octets: S modulo 2⁶⁴.
    O64,
    /// The `imm15` of an I- or S-format instruction: S.
    I15,
    /// The `imm18` of a U-format instruction: S.
    U18,
    /// The `imm18` of a U-format instruction: `%hi`(S).
    Hi,
    /// The `imm15` of an I- or S-format instruction: `%lo`(S).
    Lo,
    /// The `AUIPC` at P and the instruction at P + 3: `%hi` and `%lo` of S − P.
    PcRel,
    /// The offset of a `JAL`: (S − P) / 3.
    Jal,
    /// The negative offset of a `B3`.
    B3N,
    /// The zero offset of a `B3`.
    B3Z,
    /// The positive offset of a `B3`.
    B3P,
}

impl RelocKind {
    /// Every kind.
    pub const ALL: [Self; 12] = [
        Self::Word,
        Self::O32,
        Self::O64,
        Self::I15,
        Self::U18,
        Self::Hi,
        Self::Lo,
        Self::PcRel,
        Self::Jal,
        Self::B3N,
        Self::B3Z,
        Self::B3P,
    ];

    /// The name as written in an object.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Word => "word",
            Self::O32 => "o32",
            Self::O64 => "o64",
            Self::I15 => "i15",
            Self::U18 => "u18",
            Self::Hi => "hi",
            Self::Lo => "lo",
            Self::PcRel => "pcrel",
            Self::Jal => "jal",
            Self::B3N => "b3n",
            Self::B3Z => "b3z",
            Self::B3P => "b3p",
        }
    }

    /// The kind a name denotes.
    #[must_use]
    pub fn parse(name: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|k| k.as_str() == name)
    }

    /// How many trytes the field spans.
    #[must_use]
    pub const fn size(self) -> usize {
        match self {
            Self::O32 => 4,
            Self::PcRel => 6,
            Self::O64 => 8,
            _ => 3,
        }
    }
}

impl fmt::Display for RelocKind {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

/// A field to fill in once addresses are known (spec §12.3).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Reloc {
    /// The section that holds the field.
    pub section: SectionName,
    /// The field's offset in that section.
    pub offset: usize,
    /// Which field, and what goes in it.
    pub kind: RelocKind,
    /// The address it depends on.
    pub target: Target,
    /// A number added to the target's address.
    pub addend: i128,
}

/// The entry point of an object.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Entry {
    /// A target plus an addend.
    Target(Target, i128),
    /// A fixed address.
    Abs(i128),
}

/// Where in a section the code of a source line begins (spec §12.1).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SourceLine {
    /// The section.
    pub section: SectionName,
    /// The offset of the first instruction.
    pub offset: usize,
    /// The index of the file in [`Object::files`].
    pub file: usize,
    /// The line, from 1, or 0 for code without a known source.
    pub line: u32,
}

/// A parsed object (spec §12.1).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Object {
    /// The sections, in file order.
    pub sections: Vec<Section>,
    /// The symbols it defines.
    pub symbols: Vec<Symbol>,
    /// The symbols it uses but does not define.
    pub externs: Vec<String>,
    /// The relocations.
    pub relocs: Vec<Reloc>,
    /// The entry point, if it has one.
    pub entry: Option<Entry>,
    /// The source files, for a debugger.
    pub files: Vec<String>,
    /// The source lines, in order within each section.
    pub lines: Vec<SourceLine>,
}

/// An error in the text of an object, with its line number (from 1).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ParseObjectError {
    /// The line, or `None` for an error about the whole file.
    pub line: Option<usize>,
    /// What is wrong.
    pub message: String,
}

impl fmt::Display for ParseObjectError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if let Some(line) = self.line {
            write!(f, "line {line}: ")?;
        }
        f.write_str(&self.message)
    }
}

impl std::error::Error for ParseObjectError {}

fn num(s: &str) -> Result<i128, String> {
    parse_int(s).map_err(|e| format!("{s:?}: {e}"))
}

fn size(s: &str) -> Result<usize, String> {
    usize::try_from(num(s)?).map_err(|_| format!("{s:?} is not a size"))
}

fn section_name(s: &str) -> Result<SectionName, String> {
    SectionName::parse(s).ok_or_else(|| format!("unknown section {s:?}"))
}

fn target(s: &str) -> Target {
    SectionName::parse(s).map_or_else(|| Target::Symbol(s.to_owned()), Target::Section)
}

impl Object {
    /// The section with this name, if the object has it.
    #[must_use]
    pub fn section(&self, name: &SectionName) -> Option<&Section> {
        self.sections.iter().find(|s| s.name == *name)
    }

    /// Parses the text of an object and checks it (spec §12.2).
    ///
    /// # Errors
    ///
    /// Returns the first error found, with its line when it has one.
    pub fn parse(text: &str) -> Result<Self, ParseObjectError> {
        let mut object = Self::default();
        let mut header_seen = false;
        for (index, raw) in text.lines().enumerate() {
            let content = raw.split_once('#').map_or(raw, |(before, _)| before);
            let words: Vec<&str> = content.split_whitespace().collect();
            if words.is_empty() {
                continue;
            }
            let at = |message: String| ParseObjectError {
                line: Some(index + 1),
                message,
            };
            if !header_seen {
                if words == ["TRIUNE-OBJECT", "1"] {
                    header_seen = true;
                    continue;
                }
                return Err(at(format!("expected the header {HEADER:?}")));
            }
            object.line(&words).map_err(at)?;
        }
        if !header_seen {
            return Err(ParseObjectError {
                line: None,
                message: format!("expected the header {HEADER:?}"),
            });
        }
        object.check().map_err(|message| ParseObjectError {
            line: None,
            message,
        })?;
        Ok(object)
    }

    /// A `t`, `w` or `z` line: contents of the current section.
    fn data_line(&mut self, words: &[&str]) -> Result<(), String> {
        if words.len() < 2 {
            return Err(format!("{} needs values", words[0]));
        }
        let section = self
            .sections
            .last_mut()
            .ok_or("data before the first section line")?;
        if section.name.kind == SectionKind::Bss {
            return Err("data in .bss".to_owned());
        }
        for value in &words[1..] {
            match words[0] {
                "t" => section.data.push(
                    Tryte::new(num(value)?).ok_or_else(|| format!("{value:?} is not a tryte"))?,
                ),
                "w" => section.data.extend(
                    Word::new(num(value)?)
                        .ok_or_else(|| format!("{value:?} is not a word"))?
                        .to_trytes(),
                ),
                _ => section
                    .data
                    .extend(std::iter::repeat_n(Tryte::ZERO, size(value)?)),
            }
        }
        Ok(())
    }

    fn line(&mut self, words: &[&str]) -> Result<(), String> {
        let arity = |n: usize| {
            if words.len() == n {
                Ok(())
            } else {
                Err(format!("{} takes {} values", words[0], n - 1))
            }
        };
        match words[0] {
            "section" => {
                arity(4)?;
                let name = section_name(words[1])?;
                if self.section(&name).is_some() {
                    return Err(format!("section {name} appears twice"));
                }
                let align = u32::try_from(num(words[3])?).unwrap_or(0);
                if align == 0 || MAX_ALIGN % align != 0 {
                    return Err(format!("alignment {} does not divide 24", words[3]));
                }
                self.sections.push(Section {
                    name,
                    size: size(words[2])?,
                    align,
                    data: Vec::new(),
                });
            }
            "t" | "w" | "z" => self.data_line(words)?,
            "symbol" => {
                arity(5)?;
                let binding = match words[2] {
                    "local" => Binding::Local,
                    "global" => Binding::Global,
                    b => return Err(format!("unknown binding {b:?}")),
                };
                let value = if words[3] == "abs" {
                    if binding == Binding::Local {
                        return Err("an absolute symbol must be global".to_owned());
                    }
                    SymbolValue::Abs(num(words[4])?)
                } else {
                    SymbolValue::Section(section_name(words[3])?, size(words[4])?)
                };
                self.symbols.push(Symbol {
                    name: words[1].to_owned(),
                    binding,
                    value,
                });
            }
            "extern" => {
                arity(2)?;
                self.externs.push(words[1].to_owned());
            }
            "reloc" => {
                arity(6)?;
                self.relocs.push(Reloc {
                    section: section_name(words[1])?,
                    offset: size(words[2])?,
                    kind: RelocKind::parse(words[3])
                        .ok_or_else(|| format!("unknown relocation kind {:?}", words[3]))?,
                    target: target(words[4]),
                    addend: num(words[5])?,
                });
            }
            "entry" => {
                arity(3)?;
                let entry = if words[1] == "abs" {
                    Entry::Abs(num(words[2])?)
                } else {
                    Entry::Target(target(words[1]), num(words[2])?)
                };
                if self.entry.replace(entry).is_some() {
                    return Err("a second entry line".to_owned());
                }
            }
            "file" => {
                arity(2)?;
                self.files.push(crate::map::file_name(words[1])?);
            }
            "line" => {
                arity(5)?;
                self.lines.push(SourceLine {
                    section: section_name(words[1])?,
                    offset: size(words[2])?,
                    file: size(words[3])?,
                    line: u32::try_from(num(words[4])?)
                        .map_err(|_| format!("{:?} is not a line", words[4]))?,
                });
            }
            k => return Err(format!("unknown keyword {k:?}")),
        }
        Ok(())
    }

    /// Checks the rules of spec §12.2 that span several lines.
    ///
    /// # Errors
    ///
    /// Returns a message for the first rule broken.
    pub fn check(&self) -> Result<(), String> {
        for s in &self.sections {
            if s.data.len() > s.size {
                return Err(format!(
                    "section {} holds {} trytes but its size is {}",
                    s.name,
                    s.data.len(),
                    s.size
                ));
            }
        }
        let in_section = |name: &SectionName, offset: usize, len: usize| {
            self.section(name)
                .is_some_and(|s| offset.checked_add(len).is_some_and(|end| end <= s.size))
        };
        let mut defined = HashSet::new();
        for sym in &self.symbols {
            if !defined.insert(sym.name.as_str()) {
                return Err(format!("symbol {:?} is defined twice", sym.name));
            }
            if let SymbolValue::Section(name, offset) = &sym.value {
                // A label may sit at the end of its section.
                if !in_section(name, *offset, 0) {
                    return Err(format!("symbol {:?} lies outside {name}", sym.name));
                }
            }
        }
        for name in &self.externs {
            if defined.contains(name.as_str()) {
                return Err(format!("symbol {name:?} is both defined and extern"));
            }
        }
        let known = |t: &Target| match t {
            Target::Section(s) => self.section(s).is_some(),
            Target::Symbol(name) => {
                defined.contains(name.as_str()) || self.externs.iter().any(|e| e == name)
            }
        };
        for r in &self.relocs {
            if !in_section(&r.section, r.offset, r.kind.size()) {
                return Err(format!(
                    "relocation at {} {} lies outside the section",
                    r.section, r.offset
                ));
            }
            if r.section.kind == SectionKind::Bss {
                return Err("relocation in .bss".to_owned());
            }
            if !known(&r.target) {
                return Err(format!("relocation target {} is not declared", r.target));
            }
        }
        for l in &self.lines {
            if !in_section(&l.section, l.offset, 0) {
                return Err(format!("a line lies outside {}", l.section));
            }
            if l.file >= self.files.len() {
                return Err(format!("a line names file {}, which is not there", l.file));
            }
        }
        if let Some(Entry::Target(t, _)) = &self.entry {
            if !known(t) {
                return Err(format!("entry target {t} is not declared"));
            }
        }
        Ok(())
    }

    /// The object as text (spec §12.2).
    #[must_use]
    pub fn to_text(&self, comment: &str) -> String {
        let mut out = String::new();
        writeln!(out, "{HEADER}").unwrap();
        if !comment.is_empty() {
            writeln!(out, "# {comment}").unwrap();
        }
        for s in &self.sections {
            writeln!(out, "section {} {} {}", s.name, s.size, s.align).unwrap();
            if s.name.kind == SectionKind::Text {
                write_code(&mut out, &s.data);
            } else {
                write_trytes(&mut out, &s.data);
            }
        }
        for sym in &self.symbols {
            let binding = match sym.binding {
                Binding::Local => "local",
                Binding::Global => "global",
            };
            match &sym.value {
                SymbolValue::Section(s, offset) => {
                    writeln!(out, "symbol {} {binding} {s} {offset}", sym.name).unwrap();
                }
                SymbolValue::Abs(v) => {
                    writeln!(out, "symbol {} {binding} abs {v}", sym.name).unwrap();
                }
            }
        }
        for name in &self.externs {
            writeln!(out, "extern {name}").unwrap();
        }
        for r in &self.relocs {
            writeln!(
                out,
                "reloc {} {} {} {} {}",
                r.section, r.offset, r.kind, r.target, r.addend
            )
            .unwrap();
        }
        match &self.entry {
            Some(Entry::Target(t, addend)) => writeln!(out, "entry {t} {addend}").unwrap(),
            Some(Entry::Abs(v)) => writeln!(out, "entry abs {}", Hept(*v)).unwrap(),
            None => {}
        }
        for name in &self.files {
            writeln!(out, "file {}", crate::map::file_word(name)).unwrap();
        }
        for l in &self.lines {
            writeln!(out, "line {} {} {} {}", l.section, l.offset, l.file, l.line).unwrap();
        }
        out
    }
}

/// Writes trytes as `t` lines, with runs of zeros as `z` lines.
fn write_trytes(out: &mut String, data: &[Tryte]) {
    let mut line: Vec<String> = Vec::new();
    let flush = |out: &mut String, line: &mut Vec<String>| {
        if !line.is_empty() {
            writeln!(out, "t {}", line.join(" ")).unwrap();
            line.clear();
        }
    };
    let mut i = 0;
    while i < data.len() {
        let zeros = data[i..].iter().take_while(|t| **t == Tryte::ZERO).count();
        if zeros >= 12 {
            flush(out, &mut line);
            writeln!(out, "z {zeros}").unwrap();
            i += zeros;
            continue;
        }
        line.push(data[i].to_string());
        if line.len() == 12 {
            flush(out, &mut line);
        }
        i += 1;
    }
    flush(out, &mut line);
}

/// Writes code as `w` lines with the disassembly of each instruction, and
/// whatever does not decode as `t` lines.
fn write_code(out: &mut String, data: &[Tryte]) {
    let mut start = 0;
    let mut i = 0;
    while i < data.len() {
        let decoded = data
            .get(i..i + 3)
            .filter(|_| i % 3 == 0)
            .map(|t| Word::from_trytes([t[0], t[1], t[2]]))
            .and_then(|w| Instruction::decode(w).ok().map(|inst| (w, inst)));
        if let Some((w, inst)) = decoded {
            write_trytes(out, &data[start..i]);
            let word = Hept(w.into()).to_string();
            writeln!(out, "w {word:<12} # {i:>5}  {inst}").unwrap();
            i += 3;
            start = i;
        } else {
            i += 1;
        }
    }
    write_trytes(out, &data[start..]);
}

fn imm<const N: u32>(v: i128, what: &str) -> Result<Imm<N>, String> {
    i64::try_from(v)
        .ok()
        .and_then(Imm::<N>::new)
        .ok_or_else(|| format!("{what} {v} is out of range (±{})", Imm::<N>::MAX))
}

fn word_at(field: &[Tryte]) -> Word {
    Word::from_trytes([field[0], field[1], field[2]])
}

fn decode(field: &[Tryte]) -> Result<Instruction, String> {
    let w = word_at(field);
    Instruction::decode(w).map_err(|e| format!("the field holds no instruction ({w}): {e}"))
}

fn put(field: &mut [Tryte], inst: Instruction) {
    field[..3].copy_from_slice(&inst.encode().to_trytes());
}

/// Sets the `imm15` of an I- or S-format instruction.
fn set_imm15(field: &mut [Tryte], v: i128, what: &str) -> Result<(), String> {
    let new = imm::<15>(v, what)?;
    let inst = match decode(field)? {
        Instruction::Imm { op, rd, rs1, .. } => Instruction::Imm {
            op,
            rd,
            rs1,
            imm: new,
        },
        Instruction::Load { op, rd, rs1, .. } => Instruction::Load {
            op,
            rd,
            rs1,
            imm: new,
        },
        Instruction::Store { op, rs2, rs1, .. } => Instruction::Store {
            op,
            rs2,
            rs1,
            imm: new,
        },
        Instruction::LoadReal {
            format, fd, rs1, ..
        } => Instruction::LoadReal {
            format,
            fd,
            rs1,
            imm: new,
        },
        Instruction::StoreReal {
            format, fs2, rs1, ..
        } => Instruction::StoreReal {
            format,
            fs2,
            rs1,
            imm: new,
        },
        Instruction::Jalr { rd, rs1, .. } => Instruction::Jalr { rd, rs1, imm: new },
        other => return Err(format!("{other} has no imm15")),
    };
    put(field, inst);
    Ok(())
}

/// Sets the `imm18` of a U-format instruction.
fn set_imm18(field: &mut [Tryte], v: i128, what: &str) -> Result<(), String> {
    match decode(field)? {
        Instruction::Upper { op, rd, .. } => {
            put(
                field,
                Instruction::Upper {
                    op,
                    rd,
                    imm: imm::<18>(v, what)?,
                },
            );
            Ok(())
        }
        other => Err(format!("{other} is not a U-format instruction")),
    }
}

/// `(%hi(x), %lo(x))` (spec §10.4).
fn halves(x: i128) -> Result<(i128, i128), String> {
    if Word::new(x).is_none() {
        return Err(format!("{x} is not a word"));
    }
    Ok(split(x, 9))
}

/// The offset in instructions from `p` to `s`.
fn offset(s: i128, p: i128) -> Result<i128, String> {
    if s.rem_euclid(3) != 0 {
        return Err(format!("the target {} is not a multiple of 3", Hept(s)));
    }
    Ok((s - p) / 3)
}

fn octets(field: &mut [Tryte], v: i128, n: usize) {
    let mut u = v.rem_euclid(1 << (8 * n));
    for t in field.iter_mut().take(n) {
        *t = Tryte::new(u % 256).expect("an octet fits a tryte");
        u /= 256;
    }
}

/// Writes the value of a relocation into its field (spec §12.3).
///
/// `field` starts at the field and spans at least [`RelocKind::size`]
/// trytes; `s` is the target's address plus the addend and `p` the field's
/// address.
///
/// # Errors
///
/// Returns a message if the value does not fit, a branch target is not a
/// multiple of 3, or the field does not hold the instruction the kind needs.
pub fn apply(kind: RelocKind, field: &mut [Tryte], s: i128, p: i128) -> Result<(), String> {
    match kind {
        RelocKind::Word => {
            let w = Word::new(s).ok_or_else(|| format!("{s} does not fit a word"))?;
            field[..3].copy_from_slice(&w.to_trytes());
        }
        RelocKind::O32 => {
            if !(-(1 << 31)..1 << 32).contains(&s) {
                return Err(format!("{s} does not fit 32 bits"));
            }
            octets(field, s, 4);
        }
        RelocKind::O64 => octets(field, s, 8),
        RelocKind::I15 => set_imm15(field, s, "immediate")?,
        RelocKind::U18 => set_imm18(field, s, "upper immediate")?,
        RelocKind::Hi => set_imm18(field, halves(s)?.0, "%hi")?,
        RelocKind::Lo => set_imm15(field, halves(s)?.1, "%lo")?,
        RelocKind::PcRel => {
            let (h, l) = halves(wrap(s - p, Word::TRITS))?;
            match decode(field)? {
                Instruction::Upper { .. } => set_imm18(field, h, "%hi")?,
                other => return Err(format!("{other} is not AUIPC")),
            }
            set_imm15(&mut field[3..], l, "%lo")?;
        }
        RelocKind::Jal => match decode(field)? {
            Instruction::Jal { rd, .. } => put(
                field,
                Instruction::Jal {
                    rd,
                    imm: imm::<18>(offset(s, p)?, "JAL offset")?,
                },
            ),
            other => return Err(format!("{other} is not JAL")),
        },
        RelocKind::B3N | RelocKind::B3Z | RelocKind::B3P => match decode(field)? {
            Instruction::B3 {
                rs1,
                rs2,
                mut off_n,
                mut off_z,
                mut off_p,
            } => {
                let new = imm::<5>(offset(s, p)?, "B3 offset")?;
                match kind {
                    RelocKind::B3N => off_n = new,
                    RelocKind::B3Z => off_z = new,
                    _ => off_p = new,
                }
                put(
                    field,
                    Instruction::B3 {
                        rs1,
                        rs2,
                        off_n,
                        off_z,
                        off_p,
                    },
                );
            }
            other => return Err(format!("{other} is not B3")),
        },
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::instruction::{ImmOp, UpperOp};
    use crate::real::Format;
    use crate::reg::{FReg, Reg};

    const SAMPLE: &str = "\
TRIUNE-OBJECT 1
# a comment
section .text 6 3
w 0h652 0h1U66Z1
section .data 20 24
t 1 2 3
section .bss 9 1
symbol main global .text 0
symbol here local .data 3
symbol SIZE global abs 9
extern print
reloc .text 0 pcrel .data 3
reloc .data 0 word print 0
entry main 0
";

    #[test]
    fn parses_and_writes_back() {
        let o = Object::parse(SAMPLE).unwrap();
        assert_eq!(o.sections.len(), 3);
        assert_eq!(o.section(&SectionName::DATA).unwrap().data.len(), 3);
        assert_eq!(o.relocs[0].kind, RelocKind::PcRel);
        assert_eq!(o.relocs[1].target, Target::Symbol("print".into()));
        assert_eq!(Object::parse(&o.to_text("")).unwrap(), o);
    }

    #[test]
    fn rejects_bad_objects() {
        let bad = |edit: &str, with: &str| {
            Object::parse(&SAMPLE.replace(edit, with))
                .unwrap_err()
                .to_string()
        };
        assert_eq!(
            bad("TRIUNE-OBJECT 1", "X"),
            "line 1: expected the header \"TRIUNE-OBJECT 1\""
        );
        assert_eq!(
            bad(".data 20 24", ".data 20 5"),
            "line 5: alignment 5 does not divide 24"
        );
        assert_eq!(
            bad(".data 20 24", ".data 2 24"),
            "section .data holds 3 trytes but its size is 2"
        );
        assert_eq!(
            bad("extern print", "extern main"),
            "symbol \"main\" is both defined and extern"
        );
        assert_eq!(
            bad("word print", "word nobody"),
            "relocation target nobody is not declared"
        );
        assert_eq!(bad(".bss 9 1", ".bss 9 1\nt 1"), "line 8: data in .bss");
        assert_eq!(
            bad("reloc .text 0", "reloc .text 3"),
            "relocation at .text 3 lies outside the section"
        );
    }

    #[test]
    fn sections_have_a_kind_and_a_suffix() {
        let name = SectionName::parse(".text.main").unwrap();
        assert_eq!(name.kind, SectionKind::Text);
        assert_eq!(name.suffix, "main");
        assert_eq!(name.to_string(), ".text.main");
        assert_eq!(SectionName::parse(".bss"), Some(SectionName::BSS));
        for bad in [
            ".text.",
            ".text.1x",
            ".text.a.b",
            ".code.f",
            "text",
            ".textf",
        ] {
            assert_eq!(SectionName::parse(bad), None, "{bad}");
        }
        let text = "TRIUNE-OBJECT 1
section .text.f 3 3
w 0h91
section .text.g 6 3
section .bss.counter 4 4
symbol g global .text.g 0
symbol counter local .bss.counter 0
reloc .text.f 0 jal g 0
reloc .text.g 0 pcrel counter 0
entry .text.f 0
";
        let o = Object::parse(text).unwrap();
        assert_eq!(o.sections.len(), 3);
        assert_eq!(
            o.relocs[1].target,
            Target::Symbol("counter".into()),
            "a label, not a section"
        );
        assert_eq!(Object::parse(&o.to_text("")).unwrap(), o);
        let bad = |edit: &str, with: &str| {
            Object::parse(&text.replace(edit, with))
                .unwrap_err()
                .to_string()
        };
        assert_eq!(
            bad(".text.g 6 3", ".text.f 6 3"),
            "line 4: section .text.f appears twice"
        );
        assert_eq!(
            bad(".bss.counter 4 4", ".bss.9 4 4"),
            "line 5: unknown section \".bss.9\""
        );
        assert_eq!(
            bad("section .bss.counter 4 4", "section .bss.counter 4 4\nt 1"),
            "line 6: data in .bss"
        );
    }

    #[test]
    fn zero_runs_are_compressed() {
        let mut data = vec![Tryte::ZERO; 30];
        data[0] = Tryte::new(5).unwrap();
        let mut out = String::new();
        write_trytes(&mut out, &data);
        assert_eq!(out, "t 5\nz 29\n");
    }

    #[test]
    fn applies_instruction_relocations() {
        let auipc = Instruction::Upper {
            op: UpperOp::Auipc,
            rd: Reg::A1,
            imm: Imm::new(0).unwrap(),
        };
        let addi = Instruction::Imm {
            op: ImmOp::Addi,
            rd: Reg::A1,
            rs1: Reg::A1,
            imm: Imm::new(0).unwrap(),
        };
        let mut field: Vec<Tryte> = [auipc, addi]
            .iter()
            .flat_map(|i| i.encode().to_trytes())
            .collect();
        // LA a1, message with message 21 trytes after the AUIPC (spec §9.5).
        apply(RelocKind::PcRel, &mut field, 19_710, 19_689).unwrap();
        let words: Vec<String> = field
            .chunks(3)
            .map(|c| Instruction::decode(word_at(c)).unwrap().to_string())
            .collect();
        assert_eq!(words, ["AUIPC a1, 0", "ADDI a1, a1, 21"]);

        let mut lui = Instruction::Upper {
            op: UpperOp::Lui,
            rd: Reg::T0,
            imm: Imm::new(0).unwrap(),
        }
        .encode()
        .to_trytes();
        // 2 166 136 261 = 110 051 × 3⁹ + 2 428 (spec §6.13).
        apply(RelocKind::Hi, &mut lui, 2_166_136_261, 0).unwrap();
        assert_eq!(
            Instruction::decode(word_at(&lui)).unwrap().to_string(),
            "LUI t0, 110051"
        );
        assert!(apply(RelocKind::Jal, &mut lui, 3, 0).is_err(), "not a JAL");

        // The loads and stores of real numbers have an imm15 too (spec §13.6).
        for (text, format) in [("FLW", Format::F27), ("FLD", Format::F54)] {
            let load = Instruction::LoadReal {
                format,
                fd: FReg::new(1).unwrap(),
                rs1: Reg::T0,
                imm: Imm::new(0).unwrap(),
            };
            let mut field = load.encode().to_trytes();
            apply(RelocKind::Lo, &mut field, 2_166_136_261, 0).unwrap();
            let done = Instruction::decode(word_at(&field)).unwrap();
            assert_eq!(done.to_string(), format!("{text} f1, 2428(t0)"));
        }
        let store = Instruction::StoreReal {
            format: Format::F27,
            fs2: FReg::new(1).unwrap(),
            rs1: Reg::T0,
            imm: Imm::new(0).unwrap(),
        };
        let mut field = store.encode().to_trytes();
        apply(RelocKind::I15, &mut field, -6, 0).unwrap();
        let done = Instruction::decode(word_at(&field)).unwrap();
        assert_eq!(done.to_string(), "FSW f1, -6(t0)");
    }

    #[test]
    fn applies_data_relocations() {
        let mut field = [Tryte::ZERO; 8];
        apply(RelocKind::O64, &mut field, -19_683, 0).unwrap();
        let values: Vec<i16> = field.iter().map(|t| t.value()).collect();
        // The pointer example of spec §11.2.
        assert_eq!(values, [29, 179, 255, 255, 255, 255, 255, 255]);
        assert!(apply(RelocKind::O32, &mut field, 1 << 32, 0).is_err());
    }
}
