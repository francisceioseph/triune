//! # tos: building Triune OS
//!
//! Builds the pieces that boot Triune OS on TVM's full platform (ADR-0028):
//!
//! | Function | Builds |
//! |----------|--------|
//! | [`firmware`] | the firmware, `firmware/firmware.s` |
//! | [`kernel`] | the kernel image, from `os/kernel/`, linked at `0h2000` |
//! | [`program`] | one program of `os/user/bin/`, with the C library of `os/user/lib/`, as an executable linked at `0h3000000` |
//! | [`objc_program`] | a Triune Objective-C module, with `libtobjc`, as an executable |
//! | [`objc_c_program`] | a C program that uses `libtobjc`, the runtime of Triune Objective-C (ADR-0031) |
//! | [`system_disk`] | the disk image: every program in `/bin`, the devices in `/dev`, and the files of `os/root/` |
//! | [`mkfs::Fs`] | any file system image |
//!
//! The sources are read from the repository at run time, so that a change
//! to the C code needs no rebuild of this crate.

pub mod mkfs;

use std::collections::{BTreeSet, HashMap};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

use tisa::exec::Executable;
use tisa::image::Image;
use tricc::{Options, Stage};

/// The first address of the kernel region (spec §9.7).
pub const KERNEL_BASE: i128 = 39_366;
/// Where programs are linked: `0h3000000` (ADR-0028).
pub const USER_BASE: i128 = 1_162_261_467;
/// The blocks of the system disk, 3⁸: its programs take about a third
/// (ADR-0077).
pub const DISK_BLOCKS: usize = 6561;

/// What `tos run --display` types first, so that the session is the Workspace:
/// Log Out ends the shell, and the machine with it (ADR-0067).
pub const WORKSPACE_SESSION: &str = "workspace && exit\n";
/// The inodes of the system disk.
pub const DISK_INODES: usize = 729;

/// The `os/` directory.
#[must_use]
pub fn os_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}

fn read(path: &Path) -> Result<String, Vec<String>> {
    fs::read_to_string(path).map_err(|e| vec![format!("{}: {e}", path.display())])
}

/// Compiles a C file or assembles a TAS file into an object.
fn object(path: &Path, include: &[PathBuf]) -> Result<tld::Input, Vec<String>> {
    object_from(&path.display().to_string(), &read(path)?, include)
}

/// Compiles C text, or assembles TAS text, named `name`, into an object.
fn object_from(name: &str, text: &str, include: &[PathBuf]) -> Result<tld::Input, Vec<String>> {
    let name = name.to_owned();
    let text = text.to_owned();
    let asm = if Path::new(&name).extension().is_some_and(|e| e == "c") {
        let options = Options {
            include_dirs: include.to_vec(),
        };
        tricc::compile(&name, &text, &options, Stage::Asm)
            .map_err(|e| vec![e.to_string()])?
            .text
    } else {
        text
    };
    let object = tricc::assemble(&name, &asm)?;
    Ok(tld::Input { name, object })
}

/// The tricc runtime's support routines, without its start-up code.
fn runtime() -> Result<tld::Input, Vec<String>> {
    let (name, text) = tricc::RUNTIME
        .iter()
        .find(|(n, _)| *n == "rt.s")
        .expect("tricc has rt.s");
    let object = tricc::assemble(name, text)?;
    Ok(tld::Input {
        name: format!("<runtime>/{name}"),
        object,
    })
}

/// The files of `dir` with extension `ext`, sorted by name.
fn files(dir: &Path, ext: &str) -> Result<Vec<PathBuf>, Vec<String>> {
    let mut out: Vec<PathBuf> = fs::read_dir(dir)
        .map_err(|e| vec![format!("{}: {e}", dir.display())])?
        .filter_map(Result::ok)
        .map(|e| e.path())
        .filter(|p| p.extension().is_some_and(|e| e == ext))
        .collect();
    out.sort();
    Ok(out)
}

#[allow(clippy::needless_pass_by_value)] // the shape map_err hands over
fn link_errors(errors: Vec<tld::LinkError>) -> Vec<String> {
    errors.iter().map(ToString::to_string).collect()
}

/// The firmware of the full platform.
///
/// # Errors
///
/// Returns the assembler's messages.
pub fn firmware() -> Result<Image, Vec<String>> {
    let path = os_dir().join("../firmware/firmware.s");
    let text = read(&path)?;
    let dir = path.parent().expect("a directory");
    let reader = |p: &Path| fs::read_to_string(p);
    tas::assemble_at(&text, dir, &reader, tld::ORIGIN)
        .map(|a| a.image())
        .map_err(|es| es.iter().map(ToString::to_string).collect())
}

/// The kernel image: `start.s` first, for its entry, then the C modules and
/// the runtime, and `end.s` last, so that `kernel_end` follows everything.
///
/// # Errors
///
/// Returns the compiler's, assembler's or linker's messages.
pub fn kernel() -> Result<Image, Vec<String>> {
    kernel_with_symbols().map(|(image, _)| image)
}

/// The labels of linked objects and their addresses, sorted by address: a
/// map for reading traces and samples of `pc`.
pub type Symbols = Vec<(i128, String)>;

fn symbols(inputs: &[tld::Input], bases: &tld::Bases) -> Symbols {
    let mut out: Symbols = Vec::new();
    for (input, base) in inputs.iter().zip(bases) {
        for sym in &input.object.symbols {
            if sym.name.starts_with("__B") {
                continue; // the compiler's labels of basic blocks
            }
            if let tisa::object::SymbolValue::Section(section, offset) = &sym.value {
                out.push((base[section] + *offset as i128, sym.name.clone()));
            }
        }
    }
    out.sort();
    out
}

/// As [`kernel`], with the kernel's symbols.
///
/// # Errors
///
/// As [`kernel`].
pub fn kernel_with_symbols() -> Result<(Image, Symbols), Vec<String>> {
    let dir = os_dir().join("kernel");
    let mut inputs = vec![object(&dir.join("start.s"), &[])?];
    for c in files(&dir, "c")? {
        inputs.push(object(&c, &[])?);
    }
    inputs.push(runtime()?);
    inputs.push(object(&dir.join("end.s"), &[])?);
    let linked = tld::link_at(&inputs, KERNEL_BASE).map_err(link_errors)?;
    let syms = symbols(&inputs, &linked.bases);
    Ok((linked.image, syms))
}

/// The symbol at or below `addr`.
#[must_use]
pub fn symbol_at(symbols: &Symbols, addr: i128) -> Option<&str> {
    let i = symbols.partition_point(|(a, _)| *a <= addr);
    i.checked_sub(1).map(|i| symbols[i].1.as_str())
}

/// What `make` gives, made once in a process and cloned after: the
/// library objects are the same for every program a test builds.
fn once<T: Clone>(
    cell: &'static OnceLock<Result<T, Vec<String>>>,
    make: impl FnOnce() -> Result<T, Vec<String>>,
) -> Result<T, Vec<String>> {
    cell.get_or_init(make).clone()
}

/// The objects of the C library, with its start-up code first.
fn library() -> Result<Vec<tld::Input>, Vec<String>> {
    static CELL: OnceLock<Result<Vec<tld::Input>, Vec<String>>> = OnceLock::new();
    once(&CELL, make_library)
}

fn make_library() -> Result<Vec<tld::Input>, Vec<String>> {
    let lib = os_dir().join("user/lib");
    let include = vec![os_dir().join("user/include")];
    let mut inputs = vec![object(&lib.join("crt0.s"), &[])?];
    inputs.push(object(&lib.join("sys.s"), &[])?);
    for c in files(&lib, "c")? {
        inputs.push(object(&c, &include)?);
    }
    inputs.push(runtime()?);
    Ok(inputs)
}

/// The include directories of Triune Objective-C code: the C library's and `libtobjc`'s.
fn objc_include() -> Vec<PathBuf> {
    vec![os_dir().join("user/include"), tobjc::runtime_dir()]
}

/// The objects of `libtobjc` (ADR-0031): its C and assembly sources, and
/// the Foundation module, which `tobjc` compiles from Triune Objective-C (ADR-0035).
fn objc_library() -> Result<Vec<tld::Input>, Vec<String>> {
    static CELL: OnceLock<Result<Vec<tld::Input>, Vec<String>>> = OnceLock::new();
    once(&CELL, make_objc_library)
}

fn make_objc_library() -> Result<Vec<tld::Input>, Vec<String>> {
    let mut inputs = objc_runtime()?;
    inputs.push(object_from(
        "Foundation.c",
        &tobjc::foundation().c,
        &objc_include(),
    )?);
    Ok(inputs)
}

/// The objects of `libtobjc` written in C and assembly, without the
/// Foundation module.
fn objc_runtime() -> Result<Vec<tld::Input>, Vec<String>> {
    static CELL: OnceLock<Result<Vec<tld::Input>, Vec<String>>> = OnceLock::new();
    once(&CELL, || {
        tobjc::RUNTIME
            .iter()
            .map(|f| object(&tobjc::runtime_dir().join(f), &objc_include()))
            .collect()
    })
}

/// The program module that defines `selectors` and lists `extensions`
/// (ADR-0031, ADR-0032), with those of `foundation`, the Foundation module
/// as the program links it.
fn program_module<'a>(
    foundation: &'a tobjc::Output,
    selectors: impl IntoIterator<Item = &'a str>,
    extensions: &[tobjc::ExtensionRef],
) -> Result<tld::Input, Vec<String>> {
    let selectors = selectors
        .into_iter()
        .chain(foundation.selectors.iter().map(String::as_str));
    let mut all = foundation.extensions.clone();
    all.extend_from_slice(extensions);
    let text = tobjc::program_module(selectors, &all).map_err(|e| vec![e.to_string()])?;
    object_from("<program module>.c", &text, &objc_include())
}

/// A Triune Objective-C module compiled by `tobjc` with every method.
#[derive(Clone)]
struct ObjcModule {
    /// Its file name.
    file: String,
    /// Its source.
    text: String,
    /// What `tobjc` made of it.
    out: tobjc::Output,
}

impl ObjcModule {
    /// The module compiled again with only the methods whose selectors are
    /// in `keep` (ADR-0040), and its C compiled to an object.
    fn keeping(
        &self,
        interfaces: &HashMap<String, String>,
        keep: &BTreeSet<String>,
    ) -> Result<(tobjc::Output, tld::Input), Vec<String>> {
        let loader = tobjc::interface::from_map(interfaces);
        let out = tobjc::compile_keeping(&self.file, &self.text, &loader, Some(keep))
            .map_err(|e| vec![e])?;
        let file = &self.file;
        let c_name = format!("{}.c", file.strip_suffix(".to").unwrap_or(file));
        let object = object_from(&c_name, &out.c, &objc_include())?;
        Ok((out, object))
    }
}

/// Compiles the module at `path`, which imports modules whose interfaces
/// are in `interfaces`.
fn objc_module(
    path: &Path,
    interfaces: &HashMap<String, String>,
) -> Result<ObjcModule, Vec<String>> {
    let file = path.display().to_string();
    let text = read(path)?;
    let loader = tobjc::interface::from_map(interfaces);
    let out = tobjc::compile(&file, &text, &loader).map_err(|e| vec![e])?;
    Ok(ObjcModule { file, text, out })
}

/// The library modules of Triune Objective-C, `os/user/lib/to/M.to`
/// (ADR-0032), by name, each compiled after the modules it imports.
fn objc_modules() -> Result<HashMap<String, ObjcModule>, Vec<String>> {
    static CELL: OnceLock<Result<HashMap<String, ObjcModule>, Vec<String>>> = OnceLock::new();
    once(&CELL, make_objc_modules)
}

fn make_objc_modules() -> Result<HashMap<String, ObjcModule>, Vec<String>> {
    let mut todo: Vec<PathBuf> = files(&os_dir().join("user/lib/to"), "to").unwrap_or_default();
    let mut done: HashMap<String, ObjcModule> = HashMap::new();
    let mut interfaces: HashMap<String, String> = HashMap::new();
    while !todo.is_empty() {
        let ready = todo.iter().position(|path| {
            let Ok(text) = std::fs::read_to_string(path) else {
                return true;
            };
            let Ok(tokens) = tobjc::lex::tokens(&text) else {
                return true;
            };
            tobjc::parse::imports(&tokens)
                .iter()
                .all(|(m, _)| interfaces.contains_key(m))
        });
        // With none ready, the first one reports the import it misses.
        let path = todo.remove(ready.unwrap_or(0));
        let name = path
            .file_stem()
            .map(|s| s.to_string_lossy().into_owned())
            .unwrap_or_default();
        let module = objc_module(&path, &interfaces)?;
        interfaces.insert(name.clone(), module.out.interface.clone());
        done.insert(name, module);
    }
    Ok(done)
}

/// A C program at `path` that uses `libtobjc`, as an executable: the C
/// library, `libtobjc` and a program module for the selectors the program
/// names. Used to test the runtime with C written in the form `tobjc`
/// emits.
///
/// # Errors
///
/// Returns the compiler's, assembler's or linker's messages.
pub fn objc_c_program(path: &Path) -> Result<Executable, Vec<String>> {
    let text = read(path)?;
    let selectors = tobjc::selectors_in_c(&text);
    let mut inputs = library()?;
    inputs.insert(
        1,
        object_from(&path.display().to_string(), &text, &objc_include())?,
    );
    inputs.extend(objc_library()?);
    inputs.push(program_module(
        tobjc::foundation(),
        selectors.iter().map(String::as_str),
        &[],
    )?);
    tld::link_exec(&tld::collect(&inputs), USER_BASE).map_err(link_errors)
}

/// The names of the programs in `os/ports`, in order.
fn port_names() -> Vec<String> {
    let Ok(entries) = fs::read_dir(ports()) else {
        return Vec::new();
    };
    let mut names: Vec<String> = entries
        .filter_map(Result::ok)
        .filter(|e| e.path().is_dir())
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .collect();
    names.sort();
    names
}

/// The names of the programs in `os/user/bin` and `os/ports`.
///
/// # Errors
///
/// Returns an error if the directory cannot be read.
pub fn program_names() -> Result<Vec<String>, Vec<String>> {
    let dir = os_dir().join("user/bin");
    let mut names: Vec<String> = files(&dir, "c")?
        .into_iter()
        .chain(files(&dir, "to")?)
        .filter_map(|p| p.file_stem().map(|s| s.to_string_lossy().into_owned()))
        .chain(port_names())
        .collect();
    names.sort();
    Ok(names)
}

/// Program `name` of `os/user/bin`, as an executable: `NAME.c` in Tri-C,
/// or `NAME.to` in Triune Objective-C; or the C program of `os/ports/NAME/`.
///
/// # Errors
///
/// Returns the compiler's, assembler's or linker's messages.
pub fn program(name: &str) -> Result<Executable, Vec<String>> {
    let dir = os_dir().join("user/bin");
    let objc = dir.join(format!("{name}.to"));
    if objc.exists() {
        return objc_program(&objc);
    }
    tld::link_exec(&c_program_inputs(name)?, USER_BASE).map_err(link_errors)
}

/// Where the programs written for other systems are (ADR-0072).
fn ports() -> PathBuf {
    os_dir().join("ports")
}

/// The objects of the C program `name`, without unused sections: the one
/// file of `os/user/bin/`, or every file of `os/ports/NAME/`.
fn c_program_inputs(name: &str) -> Result<Vec<tld::Input>, Vec<String>> {
    let include = vec![os_dir().join("user/include")];
    let port = ports().join(name);
    let sources = if port.is_dir() {
        files(&port, "c")?
    } else {
        vec![os_dir().join(format!("user/bin/{name}.c"))]
    };
    let mut inputs = library()?;
    for (i, path) in sources.iter().enumerate() {
        inputs.insert(1 + i, object(path, &include)?);
    }
    Ok(tld::collect(&inputs))
}

/// The objects that program `name` is linked from, without the sections
/// it does not use: what `tld::size_map` and [`program_symbols`] read.
///
/// # Errors
///
/// As [`program`].
pub fn program_inputs(name: &str) -> Result<Vec<tld::Input>, Vec<String>> {
    let objc = os_dir().join(format!("user/bin/{name}.to"));
    if objc.exists() {
        objc_program_inputs(&objc)
    } else {
        c_program_inputs(name)
    }
}

/// The symbols of program `name`, for a profile.
///
/// # Errors
///
/// As [`program`].
pub fn program_symbols(name: &str) -> Result<Symbols, Vec<String>> {
    let inputs = program_inputs(name)?;
    let (bases, _) = tld::layout_exec(&inputs, USER_BASE);
    Ok(symbols(&inputs, &bases))
}

/// The Triune Objective-C module at `path`, as an executable: compiled by
/// `tobjc` to C, then linked with the library modules of `os/user/lib/to`
/// it imports, directly or not, the C library, `libtobjc` and the program
/// module of their selectors and extensions (ADR-0031, ADR-0032). Its
/// modules and the Foundation keep only the methods whose selectors the
/// program names (ADR-0040). Built once per source.
///
/// # Errors
///
/// Returns the messages of `tobjc`, the compiler, the assembler or the
/// linker.
pub fn objc_program(path: &Path) -> Result<Executable, Vec<String>> {
    type Built = HashMap<(PathBuf, String), Result<Executable, Vec<String>>>;
    static BUILT: std::sync::Mutex<Option<Built>> = std::sync::Mutex::new(None);
    let key = (path.to_path_buf(), read(path)?);
    if let Some(done) = BUILT
        .lock()
        .ok()
        .and_then(|b| b.as_ref().and_then(|b| b.get(&key).cloned()))
    {
        return done;
    }
    let result = build_objc_program(path);
    if let Ok(mut b) = BUILT.lock() {
        b.get_or_insert_with(HashMap::new)
            .insert(key, result.clone());
    }
    result
}

fn build_objc_program(path: &Path) -> Result<Executable, Vec<String>> {
    tld::link_exec(&objc_program_inputs(path)?, USER_BASE).map_err(link_errors)
}

/// The objects of the program whose main module is at `path`, without
/// unused sections.
fn objc_program_inputs(path: &Path) -> Result<Vec<tld::Input>, Vec<String>> {
    let mut library_modules = objc_modules()?;
    let interfaces: HashMap<String, String> = library_modules
        .iter()
        .map(|(name, m)| (name.clone(), m.out.interface.clone()))
        .collect();
    let main = objc_module(path, &interfaces)?;
    // The modules imported, directly or not, in the order first reached.
    let mut modules = vec![main];
    let mut next = 0;
    while next < modules.len() {
        for name in modules[next].out.imports.clone() {
            if let Some(m) = library_modules.remove(&name) {
                modules.push(m);
            }
        }
        next += 1;
    }
    // The selectors the program names, and the modules again with only
    // their methods (ADR-0040).
    let compiled: Vec<&tobjc::Output> = modules
        .iter()
        .map(|m| &m.out)
        .chain(std::iter::once(tobjc::foundation()))
        .collect();
    let keep = tobjc::named_selectors(&compiled);
    let mut inputs = library()?;
    let mut outs = Vec::new();
    for (i, m) in modules.iter().enumerate() {
        let (out, object) = m.keeping(&interfaces, &keep)?;
        inputs.insert(1 + i, object);
        outs.push(out);
    }
    let foundation = tobjc::foundation_keeping(&keep);
    inputs.extend(objc_runtime()?);
    inputs.push(object_from("Foundation.c", &foundation.c, &objc_include())?);
    let selectors: BTreeSet<&str> = outs
        .iter()
        .flat_map(|m| m.selectors.iter().map(String::as_str))
        .collect();
    let extensions: Vec<tobjc::ExtensionRef> = outs
        .iter()
        .flat_map(|m| m.extensions.iter().cloned())
        .collect();
    inputs.push(program_module(&foundation, selectors, &extensions)?);
    Ok(tld::collect(&inputs))
}

/// The system disk: every program in `/bin`, `/bin/[` as a second name of
/// `/bin/test`, `/dev/console`, `/dev/screen`, `/dev/pointer`, `/dev/null`,
/// an empty `/tmp`, and the files of `os/root/` at the same paths; their
/// times are 0, 1970-01-01.
///
/// # Errors
///
/// Returns the messages of a program that does not build, or of the file
/// system.
pub fn system_disk() -> Result<Vec<u8>, Vec<String>> {
    system_disk_at(0)
}

/// The system disk, its files' times `seconds` since 1970.
///
/// # Errors
///
/// As [`system_disk`].
pub fn system_disk_at(seconds: i64) -> Result<Vec<u8>, Vec<String>> {
    let mut fs = mkfs::Fs::new(DISK_BLOCKS, DISK_INODES);
    fs.set_time(seconds);
    let err = |e: mkfs::FsError| vec![e.to_string()];
    fs.add_device("/dev/console", 1).map_err(err)?;
    fs.add_device("/dev/screen", 2).map_err(err)?;
    fs.add_device("/dev/pointer", 3).map_err(err)?;
    fs.add_device("/dev/null", 4).map_err(err)?;
    fs.mkdir("/tmp").map_err(err)?;
    for name in program_names()? {
        let exec = program(&name).map_err(|mut e| {
            e.insert(0, format!("program {name}:"));
            e
        })?;
        fs.add_file(&format!("/bin/{name}"), &exec.to_octets())
            .map_err(err)?;
    }
    fs.add_link("/bin/[", "/bin/test").map_err(err)?;
    add_tree(&mut fs, &os_dir().join("root"), "")?;
    for name in port_names() {
        add_tree(&mut fs, &ports().join(name).join("root"), "")?;
    }
    fs.image().map_err(err)
}

/// Adds the files under `dir` at `prefix`.
fn add_tree(fs: &mut mkfs::Fs, dir: &Path, prefix: &str) -> Result<(), Vec<String>> {
    let Ok(entries) = fs::read_dir(dir) else {
        return Ok(());
    };
    let mut entries: Vec<PathBuf> = entries.filter_map(Result::ok).map(|e| e.path()).collect();
    entries.sort();
    for path in entries {
        let name = path.file_name().expect("a name").to_string_lossy();
        let target = format!("{prefix}/{name}");
        if path.is_dir() {
            fs.mkdir(&target).map_err(|e| vec![e.to_string()])?;
            add_tree(fs, &path, &target)?;
        } else {
            let data = fs::read(&path).map_err(|e| vec![format!("{}: {e}", path.display())])?;
            fs.add_file(&target, &data)
                .map_err(|e| vec![e.to_string()])?;
        }
    }
    Ok(())
}
