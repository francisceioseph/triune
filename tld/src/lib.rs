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
//! §12.6), with `.rodata` and `.data` on pages of their own. It may use
//! shared libraries, which [`link_library`] links at fixed addresses. Before
//! either, [`collect`]
//! can leave out the sections the entry point cannot reach (spec §12.4,
//! *Removing unused sections*).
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
use std::collections::{BTreeMap, HashMap, HashSet};

use tisa::exec::{Executable, MAX_USES, PAGE, Uses};
use tisa::image::{Image, Segment};
use tisa::map::{Line, Map, Symbol};
use tisa::notation::Hept;
use tisa::object::{
    Binding, Entry, MAX_ALIGN, Object, SectionKind, SectionName, SymbolValue, Target, apply,
};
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
    /// The end of the last section of `.text`: the end of the text segment.
    pub text: i128,
    /// The start of the constants, a multiple of a page.
    pub rodata_base: i128,
    /// The end of the last section of `.rodata`, or `rodata_base`.
    pub rodata: i128,
    /// The start of the data segment, a multiple of a page.
    pub data_base: i128,
    /// The end of the last section placed from there up to `.data`
    /// included, or `data_base`: the end of the initialized part.
    pub data: i128,
    /// The end of the last section placed, or `data_base`: the end of the
    /// data segment. Past it, a layout may round up; this does not.
    pub end: i128,
}

/// As [`layout_at`], for an executable (spec §12.6): `.rodata` and `.data`
/// each start on the first page at or after the end of the section before.
#[must_use]
pub fn layout_exec(inputs: &[Input], origin: i128) -> (Bases, Ends) {
    let (bases, ends, _) = place(inputs, origin, true);
    (bases, ends)
}

/// Places every section, with `.rodata` and `.data` on new pages if `exec`. Returns the
/// bases, the segments' ends and the cursor after the last section.
fn place(inputs: &[Input], origin: i128, exec: bool) -> (Bases, Ends, i128) {
    let mut bases: Bases = vec![HashMap::new(); inputs.len()];
    let mut cursor = origin;
    let mut last = origin;
    let mut ends = Ends {
        text: origin,
        rodata_base: origin,
        rodata: origin,
        data_base: origin,
        data: origin,
        end: origin,
    };
    for kind in SectionKind::ALL {
        if matches!(kind, SectionKind::Rodata | SectionKind::Data) && exec {
            cursor = round_up(last, PAGE.into());
            last = cursor;
        }
        match kind {
            SectionKind::Rodata => ends.rodata_base = cursor,
            SectionKind::Data => ends.data_base = cursor,
            _ => {}
        }
        if kind != SectionKind::Text {
            cursor = round_up(cursor, MAX_ALIGN.into());
        }
        for (input, base) in inputs.iter().zip(&mut bases) {
            for s in input.object.sections.iter().filter(|s| s.name.kind == kind) {
                let at = round_up(cursor, s.align.into());
                base.insert(s.name.clone(), at);
                cursor = at + s.size as i128;
                last = cursor;
            }
        }
        match kind {
            SectionKind::Text => ends.text = last,
            SectionKind::Rodata => ends.rodata = last,
            SectionKind::Data => ends.data = last,
            SectionKind::Bss => {}
        }
    }
    ends.end = last;
    (bases, ends, cursor)
}

/// The address of a symbol defined by `input`, placed at `base`.
fn address(value: &SymbolValue, base: &HashMap<SectionName, i128>) -> i128 {
    match value {
        SymbolValue::Section(s, offset) => base[s] + *offset as i128,
        SymbolValue::Abs(v) => *v,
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
            let addr = address(&sym.value, &bases[i]);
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
    outside: &Outside,
) -> Result<i128, String> {
    match target {
        Target::Section(s) => Ok(bases[i][s]),
        Target::Symbol(name) => {
            if let Some(sym) = inputs[i].object.symbols.iter().find(|s| &s.name == name) {
                return Ok(address(&sym.value, &bases[i]));
            }
            globals
                .get(name)
                .map(|&(addr, _)| addr)
                .or_else(|| outside.get(name.as_str()).copied())
                .ok_or_else(|| format!("undefined symbol {name:?}"))
        }
    }
}

/// The symbols of the libraries that a program uses, with their addresses.
type Outside<'a> = HashMap<&'a str, i128>;

/// The symbols of `uses`, and what is wrong with the list (spec §12.6): a
/// symbol that two libraries define, or a library that one of them uses and
/// that is not there with the same stamp.
fn outside<'a>(uses: &[&'a Stub], errors: &mut Vec<LinkError>) -> Outside<'a> {
    let mut error = |file: &str, message: String| {
        errors.push(LinkError {
            file: Some(file.to_owned()),
            message,
        });
    };
    let mut table: Outside = HashMap::new();
    for (i, lib) in uses.iter().enumerate() {
        for (name, &addr) in &lib.symbols {
            if table.insert(name, addr).is_some() {
                error(
                    &lib.name,
                    format!("symbol {name:?} is also in another library"),
                );
            }
        }
        if uses[..i].iter().any(|u| u.name == lib.name) {
            error(&lib.name, "the library is given twice".to_owned());
        }
        for u in &lib.uses {
            if !uses.iter().any(|l| l.name == u.name && l.stamp == u.stamp) {
                error(
                    &lib.name,
                    format!("needs the library {} it was linked with", u.name),
                );
            }
        }
    }
    if uses.len() > MAX_USES {
        errors.push(LinkError {
            file: None,
            message: format!(
                "{} libraries, and at most {MAX_USES} may be used",
                uses.len()
            ),
        });
    }
    table
}

/// What a program is linked with to use a shared library: its name, its
/// stamp and the addresses of its symbols. Its text form is what
/// `tld --symbols` writes and `tld --uses` reads.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Stub {
    /// The library's name.
    pub name: String,
    /// The stamp in its header.
    pub stamp: Word,
    /// The libraries it uses.
    pub uses: Vec<Uses>,
    /// Its global symbols, with their addresses.
    pub symbols: BTreeMap<String, i128>,
}

/// The first line of a [`Stub`]'s text.
const STUB_MAGIC: &str = "TRIUNE-LIBRARY 1";

impl fmt::Display for Stub {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        writeln!(f, "{STUB_MAGIC}")?;
        writeln!(f, "library {} {}", self.name, Hept(self.stamp.into()))?;
        for u in &self.uses {
            writeln!(f, "uses {} {}", u.name, Hept(u.stamp.into()))?;
        }
        for (name, addr) in &self.symbols {
            writeln!(f, "symbol {name} {}", Hept(*addr))?;
        }
        Ok(())
    }
}

impl Stub {
    /// Reads the text form.
    ///
    /// # Errors
    ///
    /// Returns what is wrong, with the line.
    pub fn parse(text: &str) -> Result<Self, String> {
        let mut lines = text.lines().enumerate();
        if lines.next().map(|(_, l)| l) != Some(STUB_MAGIC) {
            return Err(format!("not a library's symbols: no `{STUB_MAGIC}`"));
        }
        let mut stub = Self {
            name: String::new(),
            stamp: Word::ZERO,
            uses: Vec::new(),
            symbols: BTreeMap::new(),
        };
        for (i, line) in lines {
            let bad = || format!("line {}: {line:?} is not valid", i + 1);
            let mut words = line.split_whitespace();
            let (Some(what), Some(name), Some(value), None) =
                (words.next(), words.next(), words.next(), words.next())
            else {
                return Err(bad());
            };
            let value = tisa::notation::parse_int(value).map_err(|_| bad())?;
            let stamp = Word::new(value).ok_or_else(bad)?;
            match what {
                "library" => (stub.name, stub.stamp) = (name.to_owned(), stamp),
                "uses" => stub.uses.push(Uses {
                    name: name.to_owned(),
                    stamp,
                }),
                "symbol" => {
                    stub.symbols.insert(name.to_owned(), value);
                }
                _ => return Err(bad()),
            }
        }
        if stub.stamp == Word::ZERO || !tisa::exec::is_name(&stub.name) {
            return Err("no library named, or no stamp".to_owned());
        }
        Ok(stub)
    }
}

/// A linked shared library.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Library {
    /// Its file.
    pub file: Executable,
    /// What programs are linked with.
    pub stub: Stub,
}

/// The inputs without the sections that are not reachable from the entry
/// point (spec §12.4, *Removing unused sections*), nor the symbols,
/// relocations and external symbols that only those sections used.
///
/// The inputs come back whole when a rule on symbols or on the entry point
/// is broken: [`link`] then reports it as it would without collection.
#[must_use]
pub fn collect(inputs: &[Input]) -> Vec<Input> {
    collect_with(inputs, &[])
}

/// As [`collect`], for a program that uses the libraries `uses`.
#[must_use]
pub fn collect_with(inputs: &[Input], uses: &[&Stub]) -> Vec<Input> {
    let Some(keep) = reachable(inputs, &outside(uses, &mut Vec::new())) else {
        return inputs.to_vec();
    };
    inputs
        .iter()
        .zip(keep)
        .map(|(input, keep)| {
            let o = &input.object;
            let kept = |name: &SectionName| keep.contains(name);
            let relocs: Vec<_> = o
                .relocs
                .iter()
                .filter(|r| kept(&r.section))
                .cloned()
                .collect();
            let referred = |name: &String| {
                relocs
                    .iter()
                    .map(|r| &r.target)
                    .chain(match &o.entry {
                        Some(Entry::Target(t, _)) => Some(t),
                        _ => None,
                    })
                    .any(|t| matches!(t, Target::Symbol(n) if n == name))
            };
            Input {
                name: input.name.clone(),
                object: Object {
                    sections: o
                        .sections
                        .iter()
                        .filter(|s| kept(&s.name))
                        .cloned()
                        .collect(),
                    symbols: o
                        .symbols
                        .iter()
                        .filter(|sym| match &sym.value {
                            SymbolValue::Section(s, _) => kept(s),
                            SymbolValue::Abs(_) => true,
                        })
                        .cloned()
                        .collect(),
                    externs: o.externs.iter().filter(|n| referred(n)).cloned().collect(),
                    relocs,
                    entry: o.entry.clone(),
                    files: o.files.clone(),
                    lines: o
                        .lines
                        .iter()
                        .filter(|l| kept(&l.section))
                        .cloned()
                        .collect(),
                },
            }
        })
        .collect()
}

/// The address of every label and source line of a linked program (spec
/// §12.8), given where its sections are.
#[must_use]
pub fn debug_map(inputs: &[Input], bases: &Bases) -> Map {
    let mut map = Map::default();
    let mut files: HashMap<&str, usize> = HashMap::new();
    for (input, bases) in inputs.iter().zip(bases) {
        let o = &input.object;
        let numbers: Vec<usize> = o
            .files
            .iter()
            .map(|name| {
                *files.entry(name).or_insert_with(|| {
                    map.files.push(name.clone());
                    map.files.len() - 1
                })
            })
            .collect();
        for sym in &o.symbols {
            // The labels of the compiler's basic blocks say nothing.
            let block = sym.name.strip_prefix("__B");
            if block.is_some_and(|n| n.starts_with(|c: char| c.is_ascii_digit())) {
                continue;
            }
            if let SymbolValue::Section(section, offset) = &sym.value
                && let Some(base) = bases.get(section)
            {
                map.symbols.push(Symbol {
                    addr: base + *offset as i128,
                    name: sym.name.clone(),
                    file: numbers
                        .first()
                        .copied()
                        .filter(|_| sym.binding == Binding::Local),
                });
            }
        }
        // Code without lines does not get those of the code before it.
        for s in &o.sections {
            let first = o.lines.iter().find(|l| l.section == s.name);
            if s.name.kind == SectionKind::Text
                && s.size > 0
                && first.is_none_or(|l| l.offset > 0)
                && let Some(base) = bases.get(&s.name)
            {
                map.lines.push(Line {
                    addr: *base,
                    file: 0,
                    line: 0,
                });
            }
        }
        for l in &o.lines {
            if let Some(base) = bases.get(&l.section) {
                map.lines.push(Line {
                    addr: base + l.offset as i128,
                    file: numbers[l.file],
                    line: l.line,
                });
            }
        }
    }
    if map.files.is_empty() {
        map.lines.clear();
    }
    map.symbols.sort();
    map.lines.sort();
    map
}

/// What each input puts in the result, and what each of its sections does,
/// the largest first: the text of `tld --map`. Sizes are in trytes. A
/// section is named by the symbol at its start, if it has one.
#[must_use]
pub fn size_map(inputs: &[Input]) -> String {
    use std::fmt::Write as _;

    let size = |input: &Input, kind: SectionKind| -> u64 {
        let of_kind = input.object.sections.iter().filter(|s| s.name.kind == kind);
        of_kind.map(|s| s.size as u64).sum()
    };
    let row = |out: &mut String, sizes: &[u64], name: &str| {
        for s in sizes {
            let _ = write!(out, "{s:>8} ");
        }
        let _ = writeln!(out, "{:>8}  {name}", sizes.iter().sum::<u64>());
    };
    let mut out = String::new();
    for kind in SectionKind::ALL {
        let _ = write!(out, "{:>8} ", format!("{kind}"));
    }
    let _ = writeln!(out, "{:>8}  file", "total");
    let mut files: Vec<(Vec<u64>, &str)> = inputs
        .iter()
        .map(|i| {
            let sizes = SectionKind::ALL.iter().map(|k| size(i, *k)).collect();
            (sizes, i.name.as_str())
        })
        .collect();
    files.sort_by_key(|(sizes, _)| std::cmp::Reverse(sizes.iter().sum::<u64>()));
    let mut totals = vec![0; SectionKind::ALL.len()];
    for (sizes, name) in files.iter().filter(|(s, _)| s.iter().any(|n| *n > 0)) {
        row(&mut out, sizes, name);
        for (t, s) in totals.iter_mut().zip(sizes) {
            *t += s;
        }
    }
    row(&mut out, &totals, "(all)");

    let mut sections = Vec::new();
    for input in inputs {
        for s in input.object.sections.iter().filter(|s| s.size > 0) {
            let label = input
                .object
                .symbols
                .iter()
                .find(|sym| matches!(&sym.value, SymbolValue::Section(n, 0) if *n == s.name));
            let name = label.map_or_else(|| s.name.to_string(), |l| l.name.clone());
            sections.push((s.size, s.name.kind, name, input.name.as_str()));
        }
    }
    sections.sort_by_key(|(size, ..)| std::cmp::Reverse(*size));
    out.push('\n');
    for (size, kind, name, file) in sections {
        let _ = writeln!(out, "{size:>8} {kind:<8} {name}  ({file})");
    }
    out
}

/// The sections of each input reachable from the entry point, or `None`
/// if a global symbol is defined twice, an external one never, or there is
/// not exactly one entry point given by a target.
fn reachable(inputs: &[Input], outside: &Outside) -> Option<Vec<HashSet<SectionName>>> {
    // Where each global symbol is defined: its input and its section, if
    // it has one.
    let mut defined: HashMap<&str, (usize, Option<&SectionName>)> = HashMap::new();
    for (i, input) in inputs.iter().enumerate() {
        for sym in &input.object.symbols {
            if sym.binding == Binding::Global {
                let section = match &sym.value {
                    SymbolValue::Section(s, _) => Some(s),
                    SymbolValue::Abs(_) => None,
                };
                if defined.insert(&sym.name, (i, section)).is_some() {
                    return None;
                }
            }
        }
    }
    let externs = inputs.iter().flat_map(|input| &input.object.externs);
    if externs
        .clone()
        .any(|name| !defined.contains_key(name.as_str()) && !outside.contains_key(name.as_str()))
    {
        return None;
    }
    // The section a target of input `i` lies in, if any.
    let section_of = |i: usize, t: &Target| -> Option<(usize, SectionName)> {
        match t {
            Target::Section(s) => Some((i, s.clone())),
            Target::Symbol(name) => {
                let local = inputs[i].object.symbols.iter().find(|s| &s.name == name);
                match local.map(|s| &s.value) {
                    Some(SymbolValue::Section(s, _)) => Some((i, s.clone())),
                    Some(SymbolValue::Abs(_)) => None,
                    None => {
                        let (j, s) = defined.get(name.as_str())?;
                        s.map(|s| (*j, s.clone()))
                    }
                }
            }
        }
    };
    let mut with_entry = inputs
        .iter()
        .enumerate()
        .filter_map(|(i, input)| input.object.entry.as_ref().map(|e| (i, e)));
    let root = match (with_entry.next(), with_entry.next()) {
        (Some((i, Entry::Target(t, _))), None) => section_of(i, t)?,
        _ => return None,
    };
    let mut keep: Vec<HashSet<SectionName>> = vec![HashSet::new(); inputs.len()];
    let mut todo = vec![root];
    while let Some((i, name)) = todo.pop() {
        if !keep[i].insert(name.clone()) {
            continue;
        }
        for r in inputs[i].object.relocs.iter().filter(|r| r.section == name) {
            todo.extend(section_of(i, &r.target));
        }
    }
    Some(keep)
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
    finish(inputs, bases, end, &Outside::new(), true)
}

/// Links objects into a TRIUNE executable for Triune OS (spec §12.6), with
/// `.text` at `origin`, which must be a multiple of a page.
///
/// # Errors
///
/// As [`link`], and if `origin` is not a multiple of a page or the result
/// breaks a rule of §12.6.
pub fn link_exec(inputs: &[Input], origin: i128) -> Result<Executable, Vec<LinkError>> {
    link_exec_with(inputs, origin, &[])
}

/// As [`link_exec`], for a program that uses the libraries `uses`. A symbol
/// that both an input and a library define is the input's.
///
/// # Errors
///
/// As [`link_exec`], and if two libraries define a symbol, or one needs
/// another that is not given.
pub fn link_exec_with(
    inputs: &[Input],
    origin: i128,
    uses: &[&Stub],
) -> Result<Executable, Vec<LinkError>> {
    let mut errors = Vec::new();
    let outside = outside(uses, &mut errors);
    if !errors.is_empty() {
        return Err(errors);
    }
    let (exec, _) = segments(inputs, origin, uses, &outside, true)?;
    exec.check().map_err(|e| vec![general(e.to_string())])?;
    Ok(exec)
}

/// Links objects into the shared library `name` at `origin` (spec §12.6),
/// which may use other libraries. It has no entry point, and every global
/// symbol of it can be used.
///
/// # Errors
///
/// As [`link_exec_with`], and if an input has an entry point, or defines a
/// symbol of a library that it uses.
pub fn link_library(
    name: &str,
    inputs: &[Input],
    origin: i128,
    uses: &[&Stub],
) -> Result<Library, Vec<LinkError>> {
    let mut errors = Vec::new();
    let outside = outside(uses, &mut errors);
    if !tisa::exec::is_name(name) {
        errors.push(general(format!("{name:?} is not a library's name")));
    }
    for input in inputs {
        let mut error = |message: String| {
            errors.push(LinkError {
                file: Some(input.name.clone()),
                message,
            });
        };
        if input.object.entry.is_some() {
            error("a library has no entry point".to_owned());
        }
        for sym in &input.object.symbols {
            if sym.binding == Binding::Global && outside.contains_key(sym.name.as_str()) {
                error(format!(
                    "symbol {:?} is also in a library it uses",
                    sym.name
                ));
            }
        }
    }
    if !errors.is_empty() {
        return Err(errors);
    }
    let (mut file, bases) = segments(inputs, origin, uses, &outside, false)?;
    file.stamp = file.content_stamp();
    file.check().map_err(|e| vec![general(e.to_string())])?;
    let symbols = globals(inputs, &bases, &mut errors)
        .into_iter()
        .map(|(name, (addr, _))| (name, addr))
        .collect();
    let stub = Stub {
        name: name.to_owned(),
        stamp: file.stamp,
        uses: file.uses.clone(),
        symbols,
    };
    Ok(Library { file, stub })
}

/// An error about no input in particular.
const fn general(message: String) -> LinkError {
    LinkError {
        file: None,
        message,
    }
}

/// The file of a program, or of a library without its stamp, and where its
/// sections are.
fn segments(
    inputs: &[Input],
    origin: i128,
    uses: &[&Stub],
    outside: &Outside,
    program: bool,
) -> Result<(Executable, Bases), Vec<LinkError>> {
    if origin % i128::from(PAGE) != 0 {
        return Err(vec![general(format!(
            "the origin {} of an executable must be a multiple of {PAGE}",
            Hept(origin)
        ))]);
    }
    let (bases, ends) = layout_exec(inputs, origin);
    let linked = finish(inputs, bases, ends.end, outside, program)?;
    let mut parts = [
        (origin, ends.text),
        (ends.rodata_base, ends.rodata),
        (ends.data_base, ends.data),
    ]
    .map(|(base, end)| (base, vec![Tryte::ZERO; (end - base) as usize]));
    for segment in &linked.image.segments {
        // Two parts that touch make one segment of the image.
        let start = i128::from(segment.start);
        for (base, memory) in &mut parts {
            let from = (*base - start).max(0);
            let to = (*base + memory.len() as i128 - start).min(segment.data.len() as i128);
            if from < to {
                let at = (start + from - *base) as usize;
                let piece = &segment.data[from as usize..to as usize];
                memory[at..at + piece.len()].copy_from_slice(piece);
            }
        }
    }
    let word = |v: i128| Word::new(v).expect("checked against the address space");
    let [text, rodata, data] = parts;
    let exec = Executable {
        stamp: Word::ZERO,
        entry: linked.image.entry,
        text_base: word(text.0),
        text: text.1,
        rodata_base: word(rodata.0),
        rodata: rodata.1,
        data_base: word(data.0),
        data: data.1,
        bss_size: (ends.end - ends.data) as u64,
        uses: uses
            .iter()
            .map(|u| Uses {
                name: u.name.clone(),
                stamp: u.stamp,
            })
            .collect(),
    };
    Ok((exec, linked.bases))
}

/// Resolves symbols, applies relocations and writes the image of a layout,
/// whose entry is 0 unless it is a `program`.
fn finish(
    inputs: &[Input],
    bases: Bases,
    end: i128,
    outside: &Outside,
    program: bool,
) -> Result<Linked, Vec<LinkError>> {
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
            if !globals.contains_key(name) && !outside.contains_key(name.as_str()) {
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
            if s.name.kind == SectionKind::Bss {
                continue;
            }
            let mut data = s.data.clone();
            data.resize(s.size, Tryte::ZERO);
            sections.insert(s.name.clone(), data);
        }
        for r in &input.object.relocs {
            let Ok(target) = resolve(&r.target, i, inputs, &bases, &globals, outside) else {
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

    let entry = if program {
        entry_point(inputs, &bases, &globals, outside)
            .map_err(|message| errors.push(general(message)))
    } else {
        Ok(Word::ZERO)
    };

    if !errors.is_empty() {
        return Err(errors);
    }
    let entry = entry.expect("no errors");

    let mut segments: Vec<Segment> = Vec::new();
    for kind in &SectionKind::ALL[..3] {
        for (i, sections) in contents.iter_mut().enumerate() {
            for name in inputs[i].object.sections.iter().map(|s| &s.name) {
                if name.kind != *kind {
                    continue;
                }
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
    outside: &Outside,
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
        Entry::Target(t, addend) => resolve(t, i, inputs, bases, globals, outside)? + addend,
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
    fn an_executable_puts_each_segment_on_its_own_page() {
        let a = input(
            "a",
            "section .text 30 3\nw 0h91\nsymbol _start local .text 0\nentry .text 0\n\
             section .rodata 10 3\nt 7\nsection .data 6 3\nt 5\nsection .bss 100 3",
        );
        let e = link_exec(&[a], ORIGIN).unwrap();
        assert_eq!(e.text_base.value(), 19_683);
        assert_eq!(e.text.len(), 30, ".text ends at 19 713");
        assert_eq!(e.rodata_base.value(), 21_870);
        assert_eq!(e.rodata.len(), 28, ".rodata is at 21 888 … 21 898");
        assert_eq!(e.rodata[18].value(), 7);
        assert_eq!(e.data_base.value(), 24_057);
        assert_eq!(
            e.data.len(),
            21,
            ".data starts at 24 072 and ends at 24 078"
        );
        assert_eq!(e.data[15].value(), 5);
        assert_eq!(e.bss_size, 118, ".bss starts at 24 096 and ends at 24 196");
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

    /// A library at a fixed address, and a program that uses it (spec §12.6).
    #[test]
    fn a_program_uses_a_library_at_its_address() {
        let base = 1_219_657_095;
        let libc = input(
            "c",
            "section .text 6 3\nw 0h91\nw 0h91\nsymbol f global .text 0\n\
             symbol g global .text 3\nsection .data 3 3\nreloc .data 0 word f 0",
        );
        let libc = link_library("libc", &[libc], base, &[]).unwrap();
        assert_eq!(libc.file.entry, Word::ZERO);
        assert_eq!(libc.stub.symbols["g"], base + 3);
        assert_eq!(Stub::parse(&libc.stub.to_string()), Ok(libc.stub.clone()));

        // The program's own g wins, and the library's f is found.
        let program = input(
            "p",
            "section .text 3 3\nw 0h91\nsymbol _start local .text 0\nentry .text 0\n\
             symbol g global .text 0\nextern f\n\
             section .data 6 3\nreloc .data 0 word f 0\nreloc .data 3 word g 0",
        );
        let uses = [&libc.stub];
        let kept = collect_with(core::slice::from_ref(&program), &uses);
        assert_eq!(kept[0].object.sections.len(), 1, "nothing reaches .data");
        let e = link_exec_with(core::slice::from_ref(&program), ORIGIN, &uses).unwrap();
        assert_eq!(e.uses[0].name, "libc");
        assert_eq!(e.uses[0].stamp, libc.file.stamp);
        let at = e.data.len() - 6;
        let word = |i: usize| Word::from_trytes([e.data[i], e.data[i + 1], e.data[i + 2]]);
        assert_eq!(i128::from(word(at)), base);
        assert_eq!(i128::from(word(at + 3)), ORIGIN);
        assert_eq!(Executable::from_octets(&e.to_octets()), Ok(e));

        // A library may not define what one it uses does, and a program must
        // give every library that its libraries use.
        let more = |text: &str| link_library("more", &[input("m", text)], 2 * base, &uses);
        let errors = more("section .text 3 3\nw 0h91\nsymbol g global .text 0").unwrap_err();
        assert!(
            errors[0].message.contains("also in a library"),
            "{errors:?}"
        );
        let more = more("section .text 3 3\nw 0h91\nsymbol h global .text 0").unwrap();
        let errors = link_exec_with(&[program], ORIGIN, &[&more.stub]).unwrap_err();
        assert!(
            errors[0].message.contains("needs the library libc"),
            "{errors:?}"
        );
    }

    #[test]
    fn layout_follows_section_order_and_alignment() {
        let a = input(
            "a",
            "section .text 4 1\nsection .data 5 8\nsection .bss 2 1",
        );
        let b = input("b", "section .text 6 3\nsection .data 1 1");
        let (bases, end) = layout(&[a, b]);
        assert_eq!(bases[0][&SectionName::TEXT], 19_683);
        // 19 683 + 4 = 19 687, rounded up to a multiple of 3.
        assert_eq!(bases[1][&SectionName::TEXT], 19_689);
        // .data starts at the first multiple of 24 at or after 19 695.
        assert_eq!(bases[0][&SectionName::DATA], 19_704);
        assert_eq!(bases[1][&SectionName::DATA], 19_709);
        assert_eq!(bases[0][&SectionName::BSS], 19_728);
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

    /// Two objects with sections of their own: `main` calls `f`, which
    /// counts in `n`; `g` and its string are never used, and `table`, in
    /// `.rodata.table`, reaches `h` only through a word.
    const MAIN: &str = "section .text.main 6 3\nw 0h41 0h91\nsymbol _start local .text.main 0\n\
        extern f\nextern table\nreloc .text.main 0 jal f 0\nreloc .text.main 3 word table 0\n\
        entry .text.main 0";
    const LIB: &str = "section .text.f 6 3\nw 0hB52 0h1042\nsymbol f global .text.f 0\n\
        reloc .text.f 0 pcrel .bss.n 0\n\
        section .text.g 3 3\nw 0h1042\nsymbol g global .text.g 0\nextern unused\n\
        reloc .text.g 0 word unused 0\n\
        section .text.h 3 3\nw 0h1042\nsymbol h local .text.h 0\n\
        section .rodata.table 3 3\nsymbol table global .rodata.table 0\n\
        reloc .rodata.table 0 word h 0\n\
        section .rodata.s 4 1\nt 104 105 0 0\nsymbol s local .rodata.s 0\n\
        section .bss.n 4 4\nsection .bss.m 4 4";
    const UNUSED: &str = "section .text 3 3\nw 0h1042\nsymbol unused global .text 0";

    fn kept(inputs: &[Input]) -> Vec<Vec<String>> {
        inputs
            .iter()
            .map(|i| {
                i.object
                    .sections
                    .iter()
                    .map(|s| s.name.to_string())
                    .collect()
            })
            .collect()
    }

    #[test]
    fn collection_keeps_what_the_entry_point_reaches() {
        let inputs = [
            input("main", MAIN),
            input("lib", LIB),
            input("unused", UNUSED),
        ];
        let collected = collect(&inputs);
        assert_eq!(
            kept(&collected),
            [
                vec![".text.main"],
                vec![".text.f", ".text.h", ".rodata.table", ".bss.n"],
                vec![]
            ]
        );
        let lib = &collected[1].object;
        let names: Vec<&str> = lib.symbols.iter().map(|s| s.name.as_str()).collect();
        assert_eq!(names, ["f", "h", "table"]);
        assert_eq!(lib.externs, Vec::<String>::new(), "only g used `unused`");
        assert_eq!(lib.relocs.len(), 2);
        // The kept sections are laid out as if the others were not there.
        let (bases, _) = layout(&collected);
        assert_eq!(bases[1][&SectionName::parse(".text.f").unwrap()], 19_689);
        assert_eq!(bases[1][&SectionName::parse(".text.h").unwrap()], 19_695);
        // .text ends at 19 698; .rodata.table is on a page of its own.
        assert_eq!(link_exec(&collected, ORIGIN).unwrap().text.len(), 15);
    }

    #[test]
    fn sections_of_a_kind_follow_in_file_order() {
        let inputs = [
            input("main", MAIN),
            input("lib", LIB),
            input("unused", UNUSED),
        ];
        let (bases, _) = layout(&inputs);
        let at = |i: usize, name: &str| bases[i][&SectionName::parse(name).unwrap()];
        assert_eq!(at(0, ".text.main"), 19_683);
        assert_eq!(at(1, ".text.f"), 19_689);
        assert_eq!(at(1, ".text.g"), 19_695);
        assert_eq!(at(1, ".text.h"), 19_698);
        assert_eq!(at(2, ".text"), 19_701);
        // .rodata starts at the first multiple of 24 at or after 19 704.
        assert_eq!(at(1, ".rodata.table"), 19_704);
        assert_eq!(at(1, ".rodata.s"), 19_707);
        assert_eq!(at(1, ".bss.n"), 19_728);
        assert_eq!(at(1, ".bss.m"), 19_732);
    }

    #[test]
    fn collection_leaves_errors_to_the_linker() {
        // Without `unused`, g's extern is undefined: nothing is left out,
        // and linking reports it as it would without collection.
        let inputs = [input("main", MAIN), input("lib", LIB)];
        let collected = collect(&inputs);
        assert_eq!(kept(&collected), kept(&inputs));
        let errors = link(&collected).unwrap_err();
        assert_eq!(errors[0].to_string(), "lib: undefined symbol \"unused\"");
    }

    #[test]
    fn a_map_gives_the_sizes_largest_first() {
        let a = input(
            "a",
            "section .text.f 3 3\nw 0h91\nsection .data 5 8\nsymbol f local .text.f 0",
        );
        let b = input("b", "section .text 6 3\nsection .bss 20 1");
        let map = size_map(&[a, b]);
        let rows: Vec<Vec<&str>> = map
            .lines()
            .map(|l| l.split_whitespace().collect())
            .collect();
        assert_eq!(
            rows[0],
            [".text", ".rodata", ".data", ".bss", "total", "file"]
        );
        assert_eq!(rows[1], ["6", "0", "0", "20", "26", "b"]);
        assert_eq!(rows[2], ["3", "0", "5", "0", "8", "a"]);
        assert_eq!(rows[3], ["9", "0", "5", "20", "34", "(all)"]);
        assert_eq!(rows[5], ["20", ".bss", ".bss", "(b)"]);
        assert_eq!(rows[8], ["3", ".text", "f", "(a)"]);
    }
}
