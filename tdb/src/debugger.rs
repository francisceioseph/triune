//! The commands of `tdb`.

use std::collections::HashMap;
use std::fmt::Write as _;
use std::rc::Rc;

use tisa::map::Map;
use tisa::notation::{Hept, Ternary, parse_int};
use tisa::privileged::{Csr, Mode};
use tisa::{Reg, Tryte, Word};
use tvm::bus::Bus;
use tvm::hart::Hart;

use crate::session::{Machine, Session};
use crate::view::{Code, Maps, Place, View, ready};

/// What `help` says.
pub const HELP: &str = "\
Time goes by events: an instruction, or an interrupt that is taken.

Going on                          Going back
  c [N]    run, at most N events    rc       to the stop before
  s [N]    to the next line         rs [N]   to the line before
  n [N]    the same, over calls     rn [N]   the same, over calls
  si [N]   one instruction          rsi [N]  one instruction back
  fin      until the caller         who E    to what changed E last
  goto N   to event N, before or after now

Where to stop
  b PLACE  before the instruction   watch E  after E changes
  d [N]    forget stop N, or all    info     the stops, and the harts

Looking
  p E      an expression of C over global variables, with registers as $a0;
           p/x in heptavintimal, p/t in ternary
  bt       who called whom          regs     the registers
  l [P]    the source               dis [P [N]]  the instructions
  x P [N]  N words                  out      all that the console showed

The machine
  type T   type T at the console, with \\n for Enter; what came after now is gone
  hart N   look at hart N           q        leave

A PLACE is a function, FILE:LINE or *ADDRESS, and PROGRAM!PLACE is one of that
program or library: ls!main, libc!malloc, proc.c:120. Without PROGRAM! it is in the
program that runs, or in the kernel. An empty line does s, n, si, rs, rn or rsi again.
";

/// The most events that one command runs before it asks: some five seconds.
const PATIENCE: u64 = 100_000_000;
/// The machine waits if no program runs for so many events: a second.
const QUIET: u64 = 1_000_000;

type Result<T> = core::result::Result<T, String>;

/// What stops the machine.
#[derive(Debug)]
struct Stop {
    number: usize,
    text: String,
    kind: Kind,
}

#[derive(Debug)]
enum Kind {
    /// A hart gets to the instruction at the address, which is of the code.
    Break(Word, Code),
    /// One of the trytes changes.
    Watch(Vec<Word>, Vec<Tryte>),
}

/// What of the memory is at `places`.
fn contents(machine: &Machine, places: &[Word]) -> Vec<Tryte> {
    let ram = machine.board().ram();
    let read = |&a: &Word| ram.read(a).unwrap_or(Tryte::ZERO);
    places.iter().map(read).collect()
}

/// Whether what is at `places` is not `before`, which it then becomes.
fn changed(machine: &Machine, places: &[Word], before: &mut [Tryte]) -> bool {
    let ram = machine.board().ram();
    let mut changed = false;
    for (a, before) in places.iter().zip(before) {
        let now = ram.read(*a).unwrap_or(Tryte::ZERO);
        changed |= now != *before;
        *before = now;
    }
    changed
}

/// The lines and functions of the code that a hart runs, looked up fast.
struct Lines {
    kernel: Rc<Map>,
    /// Those of a program: its libraries and itself, each from an address on.
    program: Vec<(i128, Rc<Map>)>,
}

/// A place in the source: the map, the function and the line.
type Spot = (usize, i128, Option<(usize, u32)>);

impl Lines {
    fn new(view: &View<'_>, maps: &Maps) -> Self {
        let mut program: Vec<(i128, Rc<Map>)> = Vec::new();
        let own = view.process().map(|p| Code::Program(p.0));
        for code in maps.libraries().chain(own) {
            if let Some(map) = maps.of(&code)
                && let Some(first) = map.symbols.first().map(|s| s.addr)
            {
                program.push((first, map));
            }
        }
        program.sort_by_key(|p| p.0);
        Self {
            kernel: maps.of(&Code::Kernel).expect("it was read"),
            program,
        }
    }

    fn spot(&self, hart: &Hart) -> Option<Spot> {
        let pc = i128::from(hart.pc());
        let (index, map) = match hart.mode() {
            Mode::Machine => return None,
            Mode::Supervisor => (0, &self.kernel),
            Mode::User => {
                let i = self.program.partition_point(|p| p.0 <= pc).checked_sub(1)?;
                (i + 1, &self.program[i].1)
            }
        };
        let (_, offset) = map.symbol(pc)?;
        let i = map.lines.partition_point(|l| l.addr <= pc).checked_sub(1)?;
        let line = map.lines[i];
        Some((
            index,
            pc - offset,
            (line.line > 0).then_some((line.file, line.line)),
        ))
    }
}

/// Where a step begins, and what counts as another line for it.
struct Step {
    hart: usize,
    mode: Mode,
    satp: Word,
    lines: Lines,
    from: Option<Spot>,
    /// Whether calls are passed over: the function, where its caller's part of the
    /// stack is, and the lowest `sp` that its body has.
    over: Option<(i128, i128, i128)>,
}

impl Step {
    /// The place in the source of the machine after an event, if it counts.
    fn spot(&self, machine: &Machine) -> Option<Spot> {
        if machine.last_hart() != self.hart {
            return None;
        }
        let hart = &machine.harts()[self.hart];
        if hart.mode() != self.mode
            || self.mode == Mode::User && hart.csrs.read(Csr::Satp) != self.satp
        {
            return None;
        }
        let sp = i128::from(hart.regs.get(Reg::SP));
        if self.over.is_some_and(|(_, _, low)| sp < low) {
            return None;
        }
        let spot = self.lines.spot(hart)?;
        spot.2?;
        if self
            .over
            .is_some_and(|(function, base, _)| spot.1 != function && sp < base)
        {
            return None;
        }
        Some(spot)
    }

    /// Whether two places are on one line.
    fn same(a: Option<Spot>, b: Option<Spot>) -> bool {
        a.map(|s| (s.0, s.2)) == b.map(|s| (s.0, s.2))
    }
}

/// A machine, its past, and where to stop.
#[derive(Debug)]
pub struct Debugger {
    session: Session,
    maps: Maps,
    /// The hart that is looked at.
    hart: usize,
    stops: Vec<Stop>,
    /// How many stops there have been.
    count: usize,
    /// The command that an empty line does again.
    again: String,
    /// The source files that were shown.
    sources: HashMap<String, Vec<String>>,
}

impl Debugger {
    /// A debugger of the machine of `session`.
    #[must_use]
    pub fn new(session: Session, maps: Maps) -> Self {
        Self {
            session,
            maps,
            hart: 0,
            stops: Vec::new(),
            count: 0,
            again: String::new(),
            sources: HashMap::new(),
        }
    }

    /// The machine, and its past.
    #[must_use]
    pub const fn session(&self) -> &Session {
        &self.session
    }

    fn view(&self) -> View<'_> {
        View::new(self.session.system(), self.hart, &self.maps)
    }

    /// Does the command `line`. Returns what it has to say, or `None` for `q`.
    pub fn command(&mut self, line: &str) -> Option<String> {
        let line = line.trim();
        let line = if line.is_empty() {
            std::mem::take(&mut self.again)
        } else {
            line.to_owned()
        };
        let (name, rest) = line.split_once(char::is_whitespace).unwrap_or((&line, ""));
        let rest = rest.trim();
        if matches!(name, "q" | "quit") {
            return None;
        }
        self.again = match name {
            "s" | "n" | "si" | "rs" | "rn" | "rsi" => line.clone(),
            _ => String::new(),
        };
        let done = self.run(name, rest);
        let mut text = String::new();
        let news = self.session.news();
        for line in String::from_utf8_lossy(&news).lines() {
            let _ = writeln!(text, "| {line}");
        }
        match done {
            Ok(said) => text.push_str(&said),
            Err(e) => {
                let _ = writeln!(text, "{e}");
            }
        }
        Some(text)
    }

    fn run(&mut self, name: &str, rest: &str) -> Result<String> {
        let times = || match rest {
            "" => Ok(1),
            n => number(n).and_then(|n| u64::try_from(n).map_err(|e| e.to_string())),
        };
        match name {
            "" => Ok(String::new()),
            "help" | "h" => Ok(HELP.to_owned()),
            "c" if rest.is_empty() => self.go_on(None),
            "c" => self.go_on(Some(times()?)),
            "s" | "n" | "si" => self.repeat(times()?, |d| d.step(name)),
            "rs" | "rn" | "rsi" => self.repeat(times()?, |d| d.step_back(name)),
            "rc" => self.go_back(),
            "fin" => self.finish(),
            "goto" => {
                let to = times()?;
                self.session.go(to).map_err(|e| e.to_string())?;
                self.hart = self.session.system().last_hart();
                Ok(self.whereabouts())
            }
            "who" => self.who(rest),
            "b" | "break" => self.add_break(rest),
            "watch" => self.add_watch(rest),
            "d" | "delete" => self.delete(rest),
            "info" => Ok(self.info()),
            "p" | "print" => self.print(rest, 'd'),
            "p/x" => self.print(rest, 'x'),
            "p/t" => self.print(rest, 't'),
            "bt" | "where" => Ok(self.backtrace()),
            "regs" => Ok(self.registers()),
            "l" | "list" => self.list(rest),
            "dis" => self.disassemble(rest),
            "x" => self.words(rest),
            "out" => Ok(String::from_utf8_lossy(&self.session.output()).into_owned()),
            "type" => {
                self.session.type_keys(&keys(rest)?);
                Ok(String::new())
            }
            "hart" => {
                let n = number(rest)?;
                let harts = self.session.system().harts().len();
                self.hart = usize::try_from(n)
                    .ok()
                    .filter(|&n| n < harts)
                    .ok_or_else(|| format!("the machine has {harts} harts, from 0"))?;
                Ok(self.whereabouts())
            }
            _ => Err(format!("no command {name:?}; help lists them")),
        }
    }

    fn repeat(
        &mut self,
        times: u64,
        mut step: impl FnMut(&mut Self) -> Result<()>,
    ) -> Result<String> {
        for _ in 0..times {
            step(self)?;
        }
        Ok(self.whereabouts())
    }

    // ----- where -----

    /// Where the machine is: the event, the hart, the program and the line.
    fn whereabouts(&mut self) -> String {
        let view = self.view();
        let now = self.session.now();
        let mut out = format!("event {now}, hart {}", self.hart);
        let process = view.process();
        let mode = match view.state().mode() {
            Mode::Machine => "firmware",
            Mode::Supervisor => "kernel",
            Mode::User => "",
        };
        match (&process, mode) {
            (Some((name, pid)), "") => {
                let _ = write!(out, ", {name} (process {pid})");
            }
            (Some((name, pid)), mode) => {
                let _ = write!(out, ", {mode}, for {name} (process {pid})");
            }
            (None, mode) => {
                let _ = write!(out, ", {mode}");
            }
        }
        let here = view.here();
        let _ = writeln!(out, "\n{here}");
        if let Some(stop) = self.session.stopped() {
            let _ = writeln!(out, "the machine has stopped for good: {stop:?}");
        }
        if let Some((file, line)) = here.line {
            out.push_str(&self.source(&file, line, 0));
        }
        out
    }

    /// The lines of `file` around `line`.
    fn source(&mut self, file: &str, line: u32, around: u32) -> String {
        let lines = self.sources.entry(file.to_owned()).or_insert_with(|| {
            let text = std::fs::read(file).unwrap_or_default();
            let text = String::from_utf8_lossy(&text);
            text.lines().map(str::to_owned).collect()
        });
        let mut out = String::new();
        for n in line.saturating_sub(around).max(1)..=line + around {
            if let Some(text) = lines.get(n as usize - 1) {
                let _ = writeln!(out, "{n:>6}  {text}");
            }
        }
        out
    }

    /// The address of a place, whose it is, and the place written well.
    fn place(&self, text: &str) -> Result<(i128, Code, String)> {
        let view = self.view();
        let (code, rest) = match text.split_once('!') {
            Some((name, rest)) => (Some(self.maps.named(name)?), rest),
            None => (None, text),
        };
        if let Some(address) = rest.strip_prefix('*') {
            let addr = self.integer(address)?;
            let code = code
                .or_else(|| view.code(addr))
                .ok_or("nothing is known about that address")?;
            return Ok((addr, code, format!("*{}", Hept(addr))));
        }
        let mut codes: Vec<Code> = Vec::new();
        if let Some(code) = code {
            codes.push(code);
        } else {
            let running = view.process().map(|p| Code::Program(p.0));
            codes.extend(view.here().code);
            codes.extend(running);
            codes.push(Code::Kernel);
            codes.extend(self.maps.libraries());
        }
        for code in codes {
            let Some(map) = self.maps.of(&code) else {
                continue;
            };
            let found = match rest.rsplit_once(':') {
                Some((file, line)) => {
                    let line = u32::try_from(number(line)?).map_err(|e| e.to_string())?;
                    map.addresses(file, line).map(|(line, addresses)| {
                        let first = addresses.into_iter().min().unwrap_or(0);
                        (first, format!("{file}:{line}"))
                    })
                }
                None => map.address(rest).map(|a| (a, rest.to_owned())),
            };
            if let Some((addr, name)) = found {
                let whole = if code == Code::Kernel {
                    name
                } else {
                    format!("{code}!{name}")
                };
                return Ok((addr, code, whole));
            }
        }
        Err(format!(
            "{text:?} is no place; PROGRAM!PLACE names one of another program"
        ))
    }

    // ----- expressions -----

    /// `text` with the values of the registers in the place of `$a0`.
    fn with_registers(&self, text: &str) -> Result<String> {
        let hart = self.view().state();
        let mut out = String::new();
        let mut rest = text;
        while let Some((before, after)) = rest.split_once('$') {
            out.push_str(before);
            let end = after
                .find(|c: char| !c.is_ascii_alphanumeric())
                .unwrap_or(after.len());
            let name = &after[..end];
            let value = if name == "pc" {
                hart.pc()
            } else {
                let register = name
                    .parse::<Reg>()
                    .map_err(|_| format!("no register ${name}"))?;
                hart.regs.get(register)
            };
            let _ = write!(out, "((__tword)({}))", i64::from(value));
            rest = &after[end..];
        }
        out.push_str(rest);
        Ok(out)
    }

    fn integer(&self, text: &str) -> Result<i128> {
        if let Ok(n) = parse_int(text.trim()) {
            return Ok(n);
        }
        let view = self.view();
        let (value, code) = view.eval(&self.with_registers(text)?, None)?;
        view.int(&value, code)
    }

    fn print(&self, text: &str, form: char) -> Result<String> {
        if text.is_empty() {
            return Err("p needs an expression".into());
        }
        let view = self.view();
        let (code, rest) = match text.split_once('!') {
            Some((name, rest)) if !name.is_empty() && name.chars().all(char::is_alphanumeric) => {
                match self.maps.named(name) {
                    Ok(code) => (Some(code), rest),
                    Err(_) => (None, text),
                }
            }
            _ => (None, text),
        };
        let (value, code) = view.eval(&self.with_registers(rest)?, code)?;
        let shown = match form {
            'x' => Hept(view.int(&value, code)?).to_string(),
            't' => Ternary::new(view.int(&value, code)?).to_string(),
            _ => view.show(&value, code)?,
        };
        Ok(format!("{shown}\n"))
    }

    /// The physical addresses of the trytes of the expression `text`.
    fn trytes(&self, text: &str) -> Result<Vec<Word>> {
        let view = self.view();
        let (value, _) = view.eval(&self.with_registers(text)?, None)?;
        let addr = value.addr.ok_or("it is not in memory")?;
        let size = i128::from(value.ty.size());
        if !(1..=2187).contains(&size) {
            return Err(format!("it has {size} trytes; name a part of it"));
        }
        let at = |i| view.physical(addr + i).ok_or("nothing is there");
        Ok((0..size).map(at).collect::<core::result::Result<_, _>>()?)
    }

    // ----- stops -----

    fn add(&mut self, text: String, kind: Kind) -> String {
        self.count += 1;
        let said = format!("stop {}: {text}\n", self.count);
        self.stops.push(Stop {
            number: self.count,
            text,
            kind,
        });
        said
    }

    fn add_break(&mut self, text: &str) -> Result<String> {
        let (addr, code, name) = self.place(text)?;
        let word = Word::new(addr).ok_or("that is not an address")?;
        Ok(self.add(format!("before {name}"), Kind::Break(word, code)))
    }

    fn add_watch(&mut self, text: &str) -> Result<String> {
        let places = self.trytes(text)?;
        let now = contents(self.session.system(), &places);
        Ok(self.add(format!("after {text} changes"), Kind::Watch(places, now)))
    }

    fn delete(&mut self, text: &str) -> Result<String> {
        if text.is_empty() {
            self.stops.clear();
            return Ok(String::new());
        }
        let n = number(text)?;
        let before = self.stops.len();
        self.stops.retain(|s| s.number as i128 != n);
        if self.stops.len() == before {
            return Err(format!("there is no stop {n}"));
        }
        Ok(String::new())
    }

    fn info(&self) -> String {
        let mut out = String::new();
        for s in &self.stops {
            let _ = writeln!(out, "stop {}: {}", s.number, s.text);
        }
        for n in 0..self.session.system().harts().len() {
            let view = View::new(self.session.system(), n, &self.maps);
            let runs = match view.process() {
                Some((name, pid)) => format!("{name} (process {pid})"),
                None => "no program".into(),
            };
            let _ = writeln!(out, "hart {n}: {runs}, {}", view.here());
        }
        out
    }

    // ----- time -----

    /// The first stop that the machine is at after an event.
    fn met(stops: &mut [Stop], maps: &Maps, machine: &Machine) -> Option<(usize, String)> {
        let hart = machine.last_hart();
        let pc = machine.harts()[hart].pc();
        let user = machine.harts()[hart].mode() == Mode::User;
        let mut met = None;
        for s in stops {
            let yes = match &mut s.kind {
                Kind::Watch(places, before) => changed(machine, places, before),
                Kind::Break(at, _) if *at != pc => false,
                Kind::Break(_, Code::Kernel) => !user,
                Kind::Break(_, Code::Library(_)) => user,
                Kind::Break(_, Code::Program(name)) => {
                    let view = View::new(machine, hart, maps);
                    user && view.process().is_some_and(|p| p.0 == *name)
                }
            };
            let yes = yes
                && (matches!(s.kind, Kind::Watch(..)) || ready(machine, &machine.harts()[hart]));
            if yes && met.is_none() {
                met = Some((s.number, s.text.clone()));
            }
        }
        met
    }

    /// Tells the watches what is there now.
    fn look(&mut self) {
        for s in &mut self.stops {
            if let Kind::Watch(places, before) = &mut s.kind {
                *before = contents(self.session.system(), places);
            }
        }
    }

    fn go_on(&mut self, count: Option<u64>) -> Result<String> {
        self.look();
        let start = self.session.now();
        let end = start.saturating_add(count.unwrap_or(PATIENCE));
        let mut why = String::new();
        let mut busy = start;
        while self.session.now() < end && why.is_empty() {
            let (stops, maps) = (&mut self.stops, &self.maps);
            let mut quiet = false;
            let stopped = self.session.until(|machine| {
                let now = machine.events();
                if let Some((n, text)) = Self::met(stops, maps, machine) {
                    why = format!("stop {n}: {text}\n");
                    return true;
                }
                if machine.harts()[machine.last_hart()].mode() == Mode::User {
                    busy = now;
                }
                quiet = count.is_none() && now >= busy + QUIET;
                quiet || now >= end
            });
            if !stopped.map_err(|e| e.to_string())? {
                break; // it has stopped for good
            }
            if quiet && self.session.typed_all() {
                why = "no program has run for a second: the machine waits\n".into();
            } else if quiet {
                busy = self.session.now();
            }
        }
        if why.is_empty() && count.is_none() && self.session.now() >= end {
            why = "it still runs; c goes on\n".into();
        }
        self.hart = self.session.system().last_hart();
        Ok(why + &self.whereabouts())
    }

    fn go_back(&mut self) -> Result<String> {
        self.look();
        let now = self.session.now();
        let mut why = None;
        let mut hart = self.hart;
        let (stops, maps) = (&mut self.stops, &self.maps);
        let found = self.session.last(|machine, begins| {
            let met = Self::met(stops, maps, machine);
            let Some((n, text)) = met.filter(|_| !begins) else {
                return false;
            };
            let at = machine.events();
            // Going back, a change is met from its other side: before it.
            let watch = text.starts_with("after");
            if at < now || watch {
                why = Some((n, text, watch));
                hart = machine.last_hart();
                return true;
            }
            false
        });
        if !found.map_err(|e| e.to_string())? {
            self.session.go(0).map_err(|e| e.to_string())?;
            self.hart = 0;
            return Ok(format!("the beginning\n{}", self.whereabouts()));
        }
        self.hart = hart;
        let (n, text, watch) = why.expect("it was found");
        if watch {
            let before = self.session.now() - 1;
            self.session.go(before).map_err(|e| e.to_string())?;
            let said = text.replacen("after", "before", 1);
            return Ok(format!("stop {n}: {said}\n{}", self.whereabouts()));
        }
        Ok(format!("stop {n}: {text}\n{}", self.whereabouts()))
    }

    fn who(&mut self, text: &str) -> Result<String> {
        let places = self.trytes(text)?;
        let view = self.view();
        let (value, code) = view.eval(&self.with_registers(text)?, None)?;
        let new = view.show(&value, code.clone())?;
        let mut before = contents(self.session.system(), &places);
        let mut hart = self.hart;
        let found = self.session.last(|machine, _| {
            let yes = changed(machine, &places, &mut before);
            if yes {
                hart = machine.last_hart();
            }
            yes
        });
        if !found.map_err(|e| e.to_string())? {
            return Ok(format!("{text} has been {new} since the machine began\n"));
        }
        let at = self.session.now();
        // What it was given, before the event is undone.
        let given = self.view().show(&value, code.clone());
        self.session.go(at - 1).map_err(|e| e.to_string())?;
        self.hart = hart;
        let view = self.view();
        let old = view.show(&value, code);
        let stored = view.stores().is_some_and(|(addr, size)| {
            let addr = i64::from(addr);
            let hit = |p: &Word| (addr..addr + size).contains(&i64::from(*p));
            places.iter().any(hit)
        });
        let unknown = |_| "?".to_owned();
        let (old, given) = (old.unwrap_or_else(unknown), given.unwrap_or_else(unknown));
        let mut out = format!("{text}: {old} becomes {given}\n");
        if !stored {
            out.push_str("a device writes it, and not this instruction: the disk\n");
        }
        out.push_str(&self.whereabouts());
        Ok(out)
    }

    /// What a step from here is.
    fn begin(&self, over: bool) -> Step {
        let view = self.view();
        let hart = view.state();
        let lines = Lines::new(&view, &self.maps);
        let from = lines.spot(hart);
        let over = over.then(|| {
            let (function, room) = view.room(hart.pc().into());
            let base = view.frames()[0].base;
            (function, base, base - room)
        });
        Step {
            hart: self.hart,
            mode: hart.mode(),
            satp: hart.csrs.read(Csr::Satp),
            lines,
            from,
            over,
        }
    }

    fn step(&mut self, name: &str) -> Result<()> {
        let step = self.begin(name == "n");
        let one = name == "si";
        let end = self.session.now() + PATIENCE;
        let mut last = step.from;
        let mut late = false;
        let mut busy = self.session.now();
        let stopped = self.session.until(|machine| {
            let now = machine.events();
            if machine.harts()[machine.last_hart()].mode() == Mode::User {
                busy = now;
            }
            late = now >= end || now >= busy + QUIET;
            if one {
                return late || machine.last_hart() == step.hart;
            }
            let Some(spot) = step.spot(machine) else {
                return late;
            };
            // The same line again, if another was between, as in a loop.
            let begins = !Step::same(Some(spot), last);
            if begins && !ready(machine, &machine.harts()[step.hart]) {
                return late;
            }
            last = Some(spot);
            late || begins
        });
        if late {
            return Err(format!("it did not get there\n{}", self.whereabouts()));
        }
        if !stopped.map_err(|e| e.to_string())? {
            return Err("the machine has stopped for good".into());
        }
        Ok(())
    }

    fn step_back(&mut self, name: &str) -> Result<()> {
        let now = self.session.now();
        let step = self.begin(name == "rn");
        let one = name == "rsi";
        let mut last: Option<Spot> = None;
        let found = self.session.last(|machine, begins| {
            if one {
                return !begins && machine.last_hart() == step.hart;
            }
            if begins {
                last = None;
            }
            let Some(spot) = step.spot(machine) else {
                return false;
            };
            let starts = !Step::same(Some(spot), last);
            if starts && !ready(machine, &machine.harts()[step.hart]) {
                return false;
            }
            last = Some(spot);
            starts && !begins && machine.events() < now
        });
        if !found.map_err(|e| e.to_string())? {
            return Err("nothing is before this".into());
        }
        if one {
            let before = self.session.now() - 1;
            self.session.go(before).map_err(|e| e.to_string())?;
        }
        Ok(())
    }

    fn finish(&mut self) -> Result<String> {
        let frames = self.view().frames();
        let [inner, outer, ..] = frames[..] else {
            return Err("nobody called this, as far as the stack tells".into());
        };
        let hart = self.hart;
        let mode = self.view().state().mode();
        let end = self.session.now() + PATIENCE;
        let mut late = false;
        let mut busy = self.session.now();
        let stopped = self.session.until(|machine| {
            let now = machine.events();
            if machine.harts()[machine.last_hart()].mode() == Mode::User {
                busy = now;
            }
            late = now >= end || now >= busy + QUIET;
            let h = &machine.harts()[hart];
            let there = machine.last_hart() == hart
                && h.mode() == mode
                && i128::from(h.pc()) == outer.pc
                && i128::from(h.regs.get(Reg::SP)) >= inner.base;
            there || late
        });
        if late || !stopped.map_err(|e| e.to_string())? {
            return Err(format!("it did not return\n{}", self.whereabouts()));
        }
        Ok(self.whereabouts())
    }

    // ----- looking -----

    fn backtrace(&self) -> String {
        let view = self.view();
        let mut out = String::new();
        for (i, frame) in view.frames().iter().enumerate() {
            // The line of a call is that of the instruction before the return.
            let place = if i == 0 {
                view.place(frame.pc)
            } else {
                let call = view.place(frame.pc - 3);
                Place {
                    line: call.line,
                    ..view.place(frame.pc)
                }
            };
            let of = match &place.code {
                Some(Code::Kernel) | None => String::new(),
                Some(code) => format!("{code}!"),
            };
            let _ = writeln!(out, "#{i:<3} {of}{place}");
        }
        out
    }

    fn registers(&self) -> String {
        let view = self.view();
        let hart = view.state();
        let mut out = format!("pc    {}\n", Hept(hart.pc().into()));
        for (i, r) in (-13..=13).filter_map(Reg::new).enumerate() {
            let v = hart.regs.get(r);
            let _ = write!(
                out,
                "{:<5} {:<12} {:<16}",
                r.to_string(),
                Hept(v.into()).to_string(),
                i64::from(v)
            );
            if i % 3 == 2 {
                out.truncate(out.trim_end().len());
                out.push('\n');
            }
        }
        out.truncate(out.trim_end().len());
        out.push('\n');
        out
    }

    fn list(&mut self, rest: &str) -> Result<String> {
        let view = self.view();
        let place = if rest.is_empty() {
            view.here()
        } else {
            let (addr, code, _) = self.place(rest)?;
            let line = self.maps.of(&code).and_then(|m| {
                let (file, line) = m.line(addr)?;
                Some((file.to_owned(), line))
            });
            Place {
                code: Some(code),
                addr,
                name: None,
                line,
            }
        };
        let (file, line) = place.line.ok_or("its source is not known")?;
        Ok(self.source(&file, line, 5))
    }

    /// The address and the count of `P N`; without them, `pc` and `n`.
    fn stretch(&self, rest: &str, n: i128) -> Result<(i128, i128)> {
        let (place, count) = match rest.rsplit_once(char::is_whitespace) {
            Some((place, count)) if number(count).is_ok() => (place.trim(), number(count)?),
            _ => (rest, n),
        };
        let addr = if place.is_empty() {
            self.view().state().pc().into()
        } else {
            match self.place(place) {
                Ok((addr, ..)) => addr,
                Err(e) if place.contains('!') => return Err(e),
                Err(_) => self.integer(place)?,
            }
        };
        Ok((addr, count.clamp(1, 1000)))
    }

    fn disassemble(&self, rest: &str) -> Result<String> {
        let (addr, count) = self.stretch(rest, 10)?;
        let view = self.view();
        let mut out = String::new();
        for a in (0..count).map(|i| addr + 3 * i) {
            let place = view.place(a);
            let mark = if a == i128::from(view.state().pc()) {
                '>'
            } else {
                ' '
            };
            let text = view
                .instruction(a)
                .map_or_else(|| "?".to_owned(), |i| i.to_string());
            let name = place
                .name
                .map_or(String::new(), |(n, o)| format!("{n}+{o}"));
            let _ = writeln!(out, "{mark}{:<12} {name:<24} {text}", Hept(a).to_string());
        }
        Ok(out)
    }

    fn words(&self, rest: &str) -> Result<String> {
        let (addr, count) = self.stretch(rest, 1)?;
        let view = self.view();
        let mut out = String::new();
        for a in (0..count).map(|i| addr + 3 * i) {
            let word = view
                .word(a)
                .ok_or_else(|| format!("nothing is at {}", Hept(a)))?;
            let _ = writeln!(
                out,
                "{:<12} {:<12} {}",
                Hept(a).to_string(),
                Hept(word.into()).to_string(),
                i64::from(word)
            );
        }
        Ok(out)
    }
}

fn number(text: &str) -> Result<i128> {
    parse_int(text.trim()).map_err(|_| format!("{text:?} is not a number"))
}

/// What `type` types: its text, with `\n`, `\t`, `\\` and `\xNN`.
fn keys(text: &str) -> Result<Vec<u8>> {
    let mut out = Vec::new();
    let mut rest = text.chars();
    while let Some(c) = rest.next() {
        let c = if c == '\\' {
            match rest.next() {
                Some('n') => '\n',
                Some('t') => '\t',
                Some('\\') => '\\',
                Some('x') => {
                    let two: String = rest.by_ref().take(2).collect();
                    let octet = u8::from_str_radix(&two, 16);
                    out.push(octet.map_err(|_| format!("\\x{two} is not an octet"))?);
                    continue;
                }
                _ => return Err("after \\ comes n, t, \\ or xNN".into()),
            }
        } else {
            c
        };
        out.extend(c.encode_utf8(&mut [0; 4]).bytes());
    }
    Ok(out)
}
