//! Runs the conformance suite of `conformance/` on TVM and on the reference
//! model, in lockstep.
//!
//! Each program states its expected outcome in a comment line:
//! `; expect: exit 0` or `; expect: trap <exception>`. Both machines must
//! reach that outcome, and after every instruction they must agree on `pc`
//! and every register; at the end, on every tryte of RAM.

use std::fs;
use std::path::{Path, PathBuf};

use std::collections::HashSet;

use tisa::image::Image;
use tisa::instruction::DivMode;
use tisa::{FReg, Instruction, Opcode, Reg, Word};
use tref::machine::{Exception, Machine as Model};
use tvm::env::{Environment, MinimalEnv};
use tvm::machine::{Config, Machine, RAM_BASE, Stop};

/// The smallest RAM the minimal environment allows: 3⁹ trytes (spec §9.2).
/// It keeps the reference model's memory small.
const RAM: usize = 19_683;
/// No conformance program needs more instructions than this.
const LIMIT: u64 = 100_000;

/// How a program ends.
#[derive(Clone, Debug, PartialEq, Eq)]
enum Outcome {
    /// `exit` with this status.
    Exit(u8),
    /// An exception, by its name in the specification.
    Trap(String),
}

fn suite() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../conformance")
}

/// The outcome a program's `; expect:` line states.
fn expectation(source: &str) -> Result<Outcome, String> {
    let line = source
        .lines()
        .find_map(|l| l.trim().strip_prefix("; expect:"))
        .ok_or("no `; expect:` line")?
        .trim();
    if let Some(status) = line.strip_prefix("exit ") {
        status
            .trim()
            .parse()
            .map(Outcome::Exit)
            .map_err(|e| format!("bad exit status: {e}"))
    } else if let Some(name) = line.strip_prefix("trap ") {
        Ok(Outcome::Trap(name.trim().to_string()))
    } else {
        Err(format!("bad expectation `{line}`"))
    }
}

fn assemble(source: &str) -> Result<Image, String> {
    tas::assemble(source).map(|a| a.image()).map_err(|errors| {
        errors
            .iter()
            .map(ToString::to_string)
            .collect::<Vec<_>>()
            .join("\n")
    })
}

/// The reference model in the reset state of spec §9.3.
fn boot_model(image: &Image) -> Model {
    let mut model = Model::new(RAM_BASE, RAM, image.entry);
    for segment in &image.segments {
        for (i, &t) in segment.data.iter().enumerate() {
            assert!(model.write(segment.start.wrapping_add(i as i64), t));
        }
    }
    let end = Word::new(i128::from(RAM_BASE) + RAM as i128).expect("in range");
    model.set_reg(Reg::SP, end);
    model
}

/// One step of the model, servicing `exit`: the only environment call the
/// suite uses.
fn step_model(model: &mut Model) -> Result<Option<Outcome>, String> {
    match model.step() {
        Ok(()) => Ok(None),
        Err(Exception::EnvironmentCall) => {
            if model.reg(Reg::A5) != Word::new(1).expect("1") {
                return Err("the suite may only call `exit`".into());
            }
            // wrapU(a0, 8) (spec §9.4).
            let status = model.reg(Reg::A0).value().rem_euclid(256) as u8;
            Ok(Some(Outcome::Exit(status)))
        }
        Err(e @ Exception::NotModelled(_)) => Err(e.to_string()),
        Err(e) => Ok(Some(Outcome::Trap(e.name().to_string()))),
    }
}

/// Runs `source` on both machines and returns the outcome they agree on.
fn run(source: &str) -> Result<Outcome, String> {
    let image = assemble(source)?;
    let env = MinimalEnv::new(&b""[..], Vec::new(), Vec::new());
    let mut tvm =
        Machine::boot(Config { ram_size: RAM }, &image, env).map_err(|e| format!("boot: {e}"))?;
    let mut model = boot_model(&image);
    for _ in 0..LIMIT {
        let pc = tvm.hart().pc();
        let stop = tvm.step().map_err(|e| e.to_string())?.map(|s| match s {
            Stop::Exit(status) => Outcome::Exit(status),
            Stop::Trap(trap) => Outcome::Trap(trap.cause.name().to_string()),
            Stop::StepLimit => unreachable!("step does not limit"),
        });
        let model_stop = step_model(&mut model)?;
        if stop != model_stop {
            return Err(format!(
                "at pc {pc}: TVM gives {stop:?}, the model {model_stop:?}"
            ));
        }
        if let Some(outcome) = stop {
            let tvm_ram = tvm.ram().as_slice().iter().copied();
            if !tvm_ram.eq(model.memory()) {
                return Err("TVM and the model end with different RAM".into());
            }
            check_run(&image, &tvm)?;
            return Ok(outcome);
        }
        if tvm.hart().pc() != model.pc() {
            return Err(format!("after pc {pc}: the next pc differs"));
        }
        if let Some(r) = Reg::all().find(|&r| tvm.hart().regs.get(r) != model.reg(r)) {
            return Err(format!("after pc {pc}: register {r} differs"));
        }
        if let Some(r) = FReg::all().find(|&r| tvm.hart().reals.get(r) != model.real(r)) {
            return Err(format!("after pc {pc}: register {r} differs"));
        }
    }
    Err(format!("no outcome after {LIMIT} instructions"))
}

/// Checks that `run`, which executes in blocks (ADR-0056), ends as `tvm`
/// did one instruction at a time.
fn check_run(image: &Image, tvm: &Machine<impl Environment>) -> Result<(), String> {
    let env = MinimalEnv::new(&b""[..], Vec::new(), Vec::new());
    let mut fast =
        Machine::boot(Config { ram_size: RAM }, image, env).map_err(|e| format!("boot: {e}"))?;
    fast.run(Some(LIMIT)).map_err(|e| e.to_string())?;
    let same = fast.steps() == tvm.steps()
        && fast.hart() == tvm.hart()
        && fast.ram().as_slice() == tvm.ram().as_slice();
    if same {
        Ok(())
    } else {
        Err("`run` and `step` end in different states".into())
    }
}

/// Runs `source` on TVM alone: for the programs of chapter 7, which the
/// reference model does not cover.
fn run_tvm(source: &str) -> Result<Outcome, String> {
    let image = assemble(source)?;
    let env = MinimalEnv::new(&b""[..], Vec::new(), Vec::new());
    let mut tvm =
        Machine::boot(Config { ram_size: RAM }, &image, env).map_err(|e| format!("boot: {e}"))?;
    match tvm.run(Some(LIMIT)).map_err(|e| e.to_string())? {
        Stop::Exit(status) => Ok(Outcome::Exit(status)),
        Stop::Trap(trap) => Ok(Outcome::Trap(trap.cause.name().to_string())),
        Stop::StepLimit => Err(format!("no outcome after {LIMIT} instructions")),
    }
}

/// The programs of chapter 7, in `conformance/privileged`.
fn privileged() -> PathBuf {
    suite().join("privileged")
}

/// The programs of the suite, sorted by name.
fn programs() -> Vec<PathBuf> {
    programs_in(&suite())
}

/// The programs in `dir`, sorted by name.
fn programs_in(dir: &Path) -> Vec<PathBuf> {
    let mut paths: Vec<PathBuf> = fs::read_dir(dir)
        .expect("the conformance directory")
        .map(|e| e.expect("a directory entry").path())
        .filter(|p| p.extension().is_some_and(|x| x == "s"))
        .collect();
    paths.sort();
    paths
}

#[test]
fn every_program_meets_its_expectation() {
    check_all(&programs(), run);
}

#[test]
fn every_privileged_program_meets_its_expectation_on_tvm() {
    check_all(&programs_in(&privileged()), run_tvm);
}

/// Runs every program of `paths` with `run` and checks its expectation.
fn check_all(paths: &[PathBuf], run: fn(&str) -> Result<Outcome, String>) {
    let failures: Vec<String> = paths
        .iter()
        .filter_map(|path| {
            let name = path.file_name()?.to_string_lossy().into_owned();
            let source = fs::read_to_string(path).expect("readable");
            let result = expectation(&source).and_then(|expected| {
                let got = run(&source)?;
                if got == expected {
                    Ok(())
                } else {
                    Err(format!("expected {expected:?}, got {got:?}"))
                }
            });
            result.err().map(|e| format!("{name}: {e}"))
        })
        .collect();
    assert!(failures.is_empty(), "\n{}", failures.join("\n"));
}

/// A wrong expected value makes the program exit with the number of the
/// failing check, so the suite cannot pass by accident.
#[test]
fn a_failing_check_reports_its_number() {
    let source = fs::read_to_string(suite().join("arithmetic.s")).expect("readable");
    let broken = source.replacen("LI      a1, -2", "LI      a1, -3", 1);
    assert_ne!(broken, source);
    assert_eq!(run(&broken), Ok(Outcome::Exit(2)));
    // The same holds for the programs of chapter 7.
    let source = fs::read_to_string(privileged().join("trap.s")).expect("readable");
    let broken = source.replacen("LI      a1, 4", "LI      a1, 5", 1);
    assert_ne!(broken, source);
    assert_eq!(run_tvm(&broken), Ok(Outcome::Exit(1)));
}

#[test]
fn expectations_parse() {
    assert_eq!(expectation("; expect: exit 0"), Ok(Outcome::Exit(0)));
    assert_eq!(
        expectation("x\n; expect: trap breakpoint\n"),
        Ok(Outcome::Trap("breakpoint".into()))
    );
    assert!(expectation("; nothing").is_err());
}

/// Every opcode of the base set, and every rounding mode of `DIV` and
/// `REM`, appears in at least one program of the suite.
#[test]
fn the_suite_covers_every_base_instruction() {
    let mut seen: HashSet<(Opcode, Option<DivMode>)> = HashSet::new();
    for path in programs() {
        let source = fs::read_to_string(&path).expect("readable");
        let assembly = tas::assemble(&source).expect("the suite assembles");
        for inst in assembly.items.iter().filter_map(|i| i.instruction) {
            let mode = match inst {
                Instruction::Div { mode, .. } => Some(mode),
                _ => None,
            };
            seen.insert((inst.opcode(), mode));
        }
    }
    let modes = [DivMode::Truncate, DivMode::Nearest, DivMode::Floor];
    let mut missing = Vec::new();
    let base = |op: &&Opcode| !op.is_extension_b() && !op.is_privileged();
    for &op in Opcode::ALL.iter().filter(base) {
        let wanted: Vec<Option<DivMode>> = if matches!(op, Opcode::Div | Opcode::Rem) {
            modes.iter().copied().map(Some).collect()
        } else {
            vec![None]
        };
        for m in wanted {
            if !seen.contains(&(op, m)) {
                missing.push(format!("{op:?} {m:?}"));
            }
        }
    }
    assert!(missing.is_empty(), "not covered: {missing:?}");
}

/// Every privileged instruction appears in a program of `conformance/privileged`.
#[test]
fn the_privileged_suite_covers_every_privileged_instruction() {
    let mut seen = HashSet::new();
    for path in programs_in(&privileged()) {
        let source = fs::read_to_string(&path).expect("readable");
        let assembly = tas::assemble(&source).expect("the suite assembles");
        seen.extend(
            assembly
                .items
                .iter()
                .filter_map(|i| i.instruction)
                .map(|i| i.opcode()),
        );
    }
    let missing: Vec<_> = Opcode::ALL
        .iter()
        .filter(|op| op.is_privileged() && !seen.contains(op))
        .collect();
    assert!(missing.is_empty(), "not covered: {missing:?}");
}
