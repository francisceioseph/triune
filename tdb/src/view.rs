//! What a machine that stands still says of the system in it: which program a
//! hart runs, what its addresses are called, and who called whom.

use std::cell::RefCell;
use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::rc::Rc;

use tisa::instruction::{Access, ImmOp, Instruction, StoreOp};
use tisa::map::Map;
use tisa::notation::Hept;
use tisa::paging::{self, Context};
use tisa::privileged::{Csr, Mode};
use tisa::real::Format;
use tisa::{Reg, Tryte, Word};
use tvm::bus::Bus;
use tvm::hart::Hart;
use tvm::platform::KERNEL_BASE;

use crate::eval::{self, Memory, Parsed, Value};
use crate::session::Machine;

/// The first address of programs: root entry 1 of the page tables.
const PROGRAMS: i128 = 1_162_261_467;

/// Whose code it is.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum Code {
    /// The kernel.
    Kernel,
    /// A shared library: `libc`.
    Library(String),
    /// A program, by the name of its process: `ls`.
    Program(String),
}

impl core::fmt::Display for Code {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        match self {
            Self::Kernel => f.write_str("kernel"),
            Self::Library(name) | Self::Program(name) => f.write_str(name),
        }
    }
}

/// The maps that `tos` wrote, and expressions that were read before.
pub struct Maps {
    dir: PathBuf,
    kernel: Rc<Map>,
    libraries: Vec<(String, Rc<Map>)>,
    programs: RefCell<HashMap<String, Option<Rc<Map>>>>,
    parsed: RefCell<HashMap<Asked, Result<Rc<Parsed>, String>>>,
}

/// An expression with the file that it was first tried in, and whose code sees it.
type Asked = (String, Code);

impl core::fmt::Debug for Maps {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.debug_struct("Maps")
            .field("dir", &self.dir)
            .finish_non_exhaustive()
    }
}

fn read_map(path: &Path) -> Result<Rc<Map>, String> {
    let fail = |e: String| format!("{}: {e}", path.display());
    let text = fs::read_to_string(path).map_err(|e| fail(e.to_string()))?;
    Map::parse(&text).map(Rc::new).map_err(fail)
}

impl Maps {
    /// The maps in `dir`, `maps/` of what `tos` built.
    ///
    /// # Errors
    ///
    /// Returns which map cannot be read. Those of programs are read when they are
    /// first needed.
    pub fn open(dir: &Path) -> Result<Self, String> {
        let kernel = read_map(&dir.join("kernel.map"))?;
        let mut libraries = Vec::new();
        let list = fs::read_dir(dir.join("lib"));
        for entry in list.map_err(|e| format!("{}/lib: {e}", dir.display()))? {
            let path = entry.map_err(|e| e.to_string())?.path();
            if let Some(name) = path.file_stem().filter(|_| path.extension().is_some()) {
                libraries.push((name.to_string_lossy().into_owned(), read_map(&path)?));
            }
        }
        let base = |m: &(String, Rc<Map>)| m.1.symbols.first().map(|s| s.addr);
        libraries.sort_by_key(base);
        Ok(Self {
            dir: dir.to_owned(),
            kernel,
            libraries,
            programs: RefCell::default(),
            parsed: RefCell::default(),
        })
    }

    /// The shared libraries, in the order of their addresses.
    pub fn libraries(&self) -> impl Iterator<Item = Code> + '_ {
        self.libraries.iter().map(|l| Code::Library(l.0.clone()))
    }

    /// The kernel, a library or a program by its name.
    ///
    /// # Errors
    ///
    /// Returns an error if there is no map of it.
    pub fn named(&self, name: &str) -> Result<Code, String> {
        let code = if name == "kernel" {
            Code::Kernel
        } else if self.libraries.iter().any(|l| l.0 == name) {
            Code::Library(name.to_owned())
        } else {
            Code::Program(name.to_owned())
        };
        match self.of(&code) {
            Some(_) => Ok(code),
            None => Err(format!("there is no program or library {name:?}")),
        }
    }

    /// The map of `code`, if there is one.
    #[must_use]
    pub fn of(&self, code: &Code) -> Option<Rc<Map>> {
        match code {
            Code::Kernel => Some(Rc::clone(&self.kernel)),
            Code::Library(name) => {
                let found = self.libraries.iter().find(|l| l.0 == *name)?;
                Some(Rc::clone(&found.1))
            }
            Code::Program(name) => {
                let mut programs = self.programs.borrow_mut();
                let read = || self.program(name).and_then(|p| read_map(&p).ok());
                programs.entry(name.clone()).or_insert_with(read).clone()
            }
        }
    }

    /// The file of the map of the program that a process called `name` runs. The
    /// kernel keeps the first 15 octets of a name.
    fn program(&self, name: &str) -> Option<PathBuf> {
        if name.is_empty() || name.contains('/') {
            return None;
        }
        let known = self.dir.join(format!("bin/{name}.map"));
        if known.exists() {
            return Some(known);
        }
        let begins = |file: &str| file == name || name.len() == 15 && file.starts_with(name);
        let stem = |p: PathBuf| p.file_stem().map(|s| s.to_string_lossy().into_owned());
        for entry in fs::read_dir(self.dir.join("apps")).ok()?.flatten() {
            let bundle = entry.path();
            if let Some(app) = stem(bundle.clone()).filter(|a| begins(a)) {
                return Some(bundle.join(format!("{app}.map")));
            }
        }
        for entry in fs::read_dir(self.dir.join("bin")).ok()?.flatten() {
            if stem(entry.path()).is_some_and(|f| begins(&f)) {
                return Some(entry.path());
            }
        }
        None
    }

    /// The library that holds the address `addr` of a program.
    fn library(&self, addr: i128) -> Option<Code> {
        let holds = |m: &Map| {
            let (first, last) = (m.symbols.first(), m.symbols.last());
            // The end of the last function is not known; a page is enough.
            first.is_some_and(|s| s.addr <= addr) && last.is_some_and(|s| addr < s.addr + 2187)
        };
        let found = self.libraries.iter().find(|l| holds(&l.1))?;
        Some(Code::Library(found.0.clone()))
    }

    /// The expression `text`, as a source file of `code` sees it: `first`, if it is
    /// given and understands it, or else the first one that does.
    fn parse(&self, text: &str, code: &Code, first: Option<&str>) -> Result<Rc<Parsed>, String> {
        let key = (format!("{}\0{text}", first.unwrap_or("")), code.clone());
        if let Some(known) = self.parsed.borrow().get(&key) {
            return known.clone();
        }
        let map = self
            .of(code)
            .ok_or_else(|| format!("there is no map of {code}"))?;
        let mut files: Vec<&str> = first.into_iter().collect();
        files.extend(map.files.iter().map(String::as_str));
        files.retain(|f| Path::new(f).extension().is_some_and(|e| e == "c"));
        let mut result = Err(format!("{code} has no source in C"));
        for file in files {
            let path = Path::new(file);
            let Ok(source) = fs::read_to_string(path) else {
                continue;
            };
            // The headers of programs are in `os/user/include`.
            let include: Vec<PathBuf> = path
                .ancestors()
                .map(|a| a.join("user/include"))
                .filter(|p| p.is_dir())
                .take(1)
                .collect();
            let parsed = eval::parse(text, path, &source, &include);
            let done = parsed.is_ok();
            if done || result.is_err() && Some(file) == first {
                result = parsed.map(Rc::new);
            } else if let (Err(old), Err(new)) = (&result, parsed)
                && old.ends_with("in C")
            {
                result = Err(new);
            }
            if done {
                break;
            }
        }
        self.parsed.borrow_mut().insert(key, result.clone());
        result
    }
}

/// Where a hart is in the text of a program.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Place {
    /// Whose code it is, if that is known.
    pub code: Option<Code>,
    /// The address.
    pub addr: i128,
    /// The name of the function, or the label before the address, and how far the
    /// address is from it.
    pub name: Option<(String, i128)>,
    /// The source file and the line.
    pub line: Option<(String, u32)>,
}

impl core::fmt::Display for Place {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        match &self.name {
            Some((name, 0)) => f.write_str(name)?,
            Some((name, offset)) => write!(f, "{name}+{offset}")?,
            None => write!(f, "{}", Hept(self.addr))?,
        }
        if let Some((file, line)) = &self.line {
            let name = Path::new(file).file_name().map(|n| n.to_string_lossy());
            write!(f, " at {}:{line}", name.unwrap_or_default())?;
        }
        Ok(())
    }
}

/// A call that has not returned.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Frame {
    /// Where it is: at `pc`, or where the call that it made returns to.
    pub pc: i128,
    /// The address just above its part of the stack: `sp` before the call.
    pub base: i128,
}

/// The physical address of `addr` for `hart`, by the page tables that it uses, if
/// there is RAM.
#[must_use]
pub fn physical(machine: &Machine, hart: &Hart, addr: Word) -> Option<Word> {
    let satp = hart.csrs.read(Csr::Satp);
    let context = Context::new(Mode::Supervisor, satp, true, true);
    let ram = machine.board().ram();
    let pa = match context.root {
        Some(root) => {
            let read = |pa: Word| ram.read_trytes(pa).ok();
            let (pte, level) = paging::walk(root, addr, read).ok()?;
            paging::Mapping::new(pte, level, paging::page(addr)).physical(addr)?
        }
        None => addr,
    };
    ram.is_backed(pa).then_some(pa)
}

/// Whether the instruction that `hart` is at is in memory. If not, it comes to
/// it a second time, when the kernel has read the page.
#[must_use]
pub fn ready(machine: &Machine, hart: &Hart) -> bool {
    hart.mode() == Mode::Machine || physical(machine, hart, hart.pc()).is_some()
}

/// One hart of a machine that stands still.
#[derive(Clone, Copy)]
pub struct View<'a> {
    machine: &'a Machine,
    hart: usize,
    maps: &'a Maps,
}

impl core::fmt::Debug for View<'_> {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.debug_struct("View")
            .field("hart", &self.hart)
            .finish_non_exhaustive()
    }
}

impl<'a> View<'a> {
    /// Hart `hart` of `machine`.
    #[must_use]
    pub const fn new(machine: &'a Machine, hart: usize, maps: &'a Maps) -> Self {
        Self {
            machine,
            hart,
            maps,
        }
    }

    /// The hart.
    #[must_use]
    pub fn state(&self) -> &'a Hart {
        &self.machine.harts()[self.hart]
    }

    /// The physical address of `addr`, by the page tables that the hart uses, if
    /// there is RAM.
    #[must_use]
    pub fn physical(&self, addr: i128) -> Option<Word> {
        physical(self.machine, self.state(), Word::new(addr)?)
    }

    /// The word at `addr`.
    #[must_use]
    pub fn word(&self, addr: i128) -> Option<Word> {
        let t = |i| self.tryte(addr + i);
        Some(Word::from_trytes([t(0)?, t(1)?, t(2)?]))
    }

    /// The instruction at `addr`.
    #[must_use]
    pub fn instruction(&self, addr: i128) -> Option<Instruction> {
        Instruction::decode(self.word(addr)?).ok()
    }

    /// The name and the number of the process that the hart runs, if the kernel
    /// has given it one.
    #[must_use]
    pub fn process(&self) -> Option<(String, i128)> {
        let thread = format!("harts[{}].thread", self.hart);
        let memory = &At(*self, Code::Kernel);
        let running = self.kernel(&thread)?.int(memory).ok()?;
        if running == 0 {
            return None;
        }
        let name = self
            .kernel(&format!("{thread}->proc->name"))?
            .text(memory)?;
        let pid = self.kernel(&format!("{thread}->proc->pid"))?;
        let pid = pid.int(memory).ok()?;
        Some((name, pid))
    }

    /// An expression over the kernel's variables.
    fn kernel(&self, text: &str) -> Option<Value> {
        let parsed = self.maps.parse(text, &Code::Kernel, None).ok()?;
        parsed.value(&At(*self, Code::Kernel)).ok()
    }

    /// Whose code is at `addr`, for this hart.
    #[must_use]
    pub fn code(&self, addr: i128) -> Option<Code> {
        if addr < KERNEL_BASE.into() {
            return None; // the firmware
        }
        if addr < PROGRAMS {
            return Some(Code::Kernel);
        }
        self.maps
            .library(addr)
            .or_else(|| self.process().map(|p| Code::Program(p.0)))
    }

    /// Where `addr` is in the text of a program.
    #[must_use]
    pub fn place(&self, addr: i128) -> Place {
        let code = self.code(addr);
        let map = code.as_ref().and_then(|c| self.maps.of(c));
        let name = map.as_ref().and_then(|m| m.symbol(addr));
        let line = map.as_ref().and_then(|m| m.line(addr));
        Place {
            addr,
            name: name.map(|(n, o)| (n.to_owned(), o)),
            line: line.map(|(f, l)| (f.to_owned(), l)),
            code,
        }
    }

    /// Where the hart is.
    #[must_use]
    pub fn here(&self) -> Place {
        self.place(self.state().pc().into())
    }

    /// The value of the expression `text`, with the names that the code at the
    /// hart's `pc` sees; or those of the kernel, or of `code` if it is given.
    ///
    /// # Errors
    ///
    /// Returns why it has none.
    pub fn eval(&self, text: &str, code: Option<Code>) -> Result<(Value, Code), String> {
        let here = self.here();
        let file = here.line.as_ref().map(|l| l.0.as_str());
        let mut tries = Vec::new();
        match (code, here.code) {
            (Some(code), at) => {
                let same = at.as_ref() == Some(&code);
                tries.push((code, file.filter(|_| same)));
            }
            (None, Some(at)) if at != Code::Kernel => {
                tries.push((at, file));
                tries.push((Code::Kernel, None));
            }
            (None, _) => tries.push((Code::Kernel, file)),
        }
        let mut result = Err(String::new());
        for (code, file) in tries {
            match self.maps.parse(text, &code, file) {
                Ok(parsed) => {
                    let value = parsed.value(&At(*self, code.clone()))?;
                    return Ok((value, code));
                }
                Err(e) => result = Err(e),
            }
        }
        result
    }

    /// The value as an integer.
    ///
    /// # Errors
    ///
    /// Returns why it is not one.
    pub fn int(&self, value: &Value, code: Code) -> Result<i128, String> {
        value.int(&At(*self, code))
    }

    /// The value as text.
    ///
    /// # Errors
    ///
    /// Returns what could not be read.
    pub fn show(&self, value: &Value, code: Code) -> Result<String, String> {
        value.show(&At(*self, code))
    }

    /// The calls that have not returned, the last first, as far as the stack tells
    /// (spec §11.6): a function takes its part of it with its first instruction,
    /// and then keeps `ra` there if it calls another. After those of the kernel
    /// come those of the program that called it.
    #[must_use]
    pub fn frames(&self) -> Vec<Frame> {
        let regs = &self.state().regs;
        let of = |r: Reg| i128::from(regs.get(r));
        let pc = self.state().pc().into();
        let mut frames = self.frames_from(pc, of(Reg::SP), of(Reg::RA));
        let called = |f: &Frame| {
            let name = self.place(f.pc).name;
            name.is_some_and(|n| n.0 == "usertrap")
        };
        if self.state().mode() == Mode::Supervisor && frames.iter().any(called) {
            let saved = |name: &str| {
                let text = format!("harts[{}].thread->tf.{name}", self.hart);
                self.kernel(&text)?.int(&At(*self, Code::Kernel)).ok()
            };
            if let (Some(pc), Some(sp), Some(ra)) = (saved("epc"), saved("sp"), saved("ra")) {
                frames.extend(self.frames_from(pc, sp, ra));
            }
        }
        frames
    }

    fn frames_from(&self, mut pc: i128, mut sp: i128, ra: i128) -> Vec<Frame> {
        let mut ra = Some(ra);
        let mut frames = Vec::new();
        while frames.len() < 1000 {
            let (start, room) = self.room(pc);
            let taken = pc > start && !(ra.is_some() && self.returns(pc));
            let size = if taken { room } else { 0 };
            let save = |a: i128| match self.instruction(a) {
                Some(Instruction::Store {
                    op: StoreOp::Sw,
                    rs2: Reg::RA,
                    rs1: Reg::SP,
                    imm,
                }) => Some((a, i128::from(imm.value()))),
                _ => None,
            };
            let saved = (start + 3..start + 60)
                .step_by(3)
                .filter(|_| size > 0)
                .find_map(save)
                .filter(|(a, _)| pc > *a);
            frames.push(Frame {
                pc,
                base: sp + size,
            });
            let back = match saved {
                Some((_, offset)) => self.word(sp + offset).map(i128::from),
                None => ra,
            };
            ra = None;
            sp += size;
            match back {
                Some(back) if back != pc && self.called(back) => pc = back,
                _ => break,
            }
        }
        frames
    }

    /// Whether a call returns to `addr`: the instruction before it keeps its place
    /// in `ra`, as far as it is in memory.
    fn called(&self, addr: i128) -> bool {
        self.place(addr).name.is_some()
            && match self.instruction(addr - 3) {
                Some(Instruction::Jal { rd, .. } | Instruction::Jalr { rd, .. }) => rd == Reg::RA,
                Some(_) => false,
                None => addr >= PROGRAMS,
            }
    }

    /// Where the function that `pc` is in begins, and how much of the stack its
    /// first instruction takes.
    #[must_use]
    pub fn room(&self, pc: i128) -> (i128, i128) {
        let start = self.place(pc).name.map_or(pc, |(_, offset)| pc - offset);
        let room = match self.instruction(start) {
            Some(Instruction::Imm {
                op: ImmOp::Addi,
                rd: Reg::SP,
                rs1: Reg::SP,
                imm,
            }) if imm.value() < 0 => -i128::from(imm.value()),
            _ => 0,
        };
        (start, room)
    }

    /// Whether the function that `pc` is in has given back its part of the stack:
    /// the instruction is its `RET`.
    fn returns(&self, pc: i128) -> bool {
        matches!(
            self.instruction(pc),
            Some(Instruction::Jalr {
                rd: Reg::ZERO,
                rs1: Reg::RA,
                ..
            })
        )
    }

    /// The physical addresses that the instruction at the hart's `pc` stores to, if
    /// it is a store.
    #[must_use]
    pub fn stores(&self) -> Option<(Word, i64)> {
        let regs = &self.state().regs;
        let at = |base: Reg, offset: i32| i128::from(regs.get(base)) + i128::from(offset);
        let (addr, size) = match self.instruction(self.state().pc().into())? {
            Instruction::Store { op, rs1, imm, .. } => {
                let size = match op.access() {
                    Access::Tryte => 1,
                    Access::Word => 3,
                    Access::Octets { count, .. } => count.into(),
                };
                (at(rs1, imm.value()), size)
            }
            Instruction::ScW { rs1, .. } => (at(rs1, 0), 3),
            Instruction::StoreReal {
                rs1, imm, format, ..
            } => {
                let size = if format == Format::F54 { 6 } else { 3 };
                (at(rs1, imm.value()), size)
            }
            _ => return None,
        };
        Some((self.physical(addr)?, size))
    }
}

impl View<'_> {
    fn tryte(&self, addr: i128) -> Option<Tryte> {
        self.machine.board().ram().read(self.physical(addr)?).ok()
    }
}

/// The memory that a hart sees, with the names of `code`.
struct At<'a>(View<'a>, Code);

impl Memory for At<'_> {
    fn tryte(&self, addr: i128) -> Option<Tryte> {
        self.0.tryte(addr)
    }

    fn address(&self, label: &str, file: &str) -> Option<i128> {
        let maps = self.0.maps;
        let own = maps.of(&self.1)?.address_in(label, file);
        own.or_else(|| {
            let mut libraries = maps.libraries.iter().filter(|_| self.1 != Code::Kernel);
            libraries.find_map(|l| l.1.address_in(label, file))
        })
    }

    fn name(&self, addr: i128) -> Option<String> {
        let place = self.0.place(addr);
        let (name, offset) = place.name?;
        // Far from a label, it is something else: the heap or a page.
        match offset {
            0 => Some(name),
            1..2187 => Some(format!("{name}+{offset}")),
            _ => None,
        }
    }
}
