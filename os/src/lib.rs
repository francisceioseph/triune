//! # tos: building Triune OS
//!
//! Builds the pieces that boot Triune OS on TVM's full platform (ADR-0028):
//!
//! | Function | Builds |
//! |----------|--------|
//! | [`firmware`] | the firmware, `firmware/firmware.s` |
//! | [`kernel`] | the kernel image, from `os/kernel/`, linked at `0h2000` |
//! | [`libraries`] | the shared libraries `libc`, `libtobjc`, `libkit` and `libtisa` (ADR-0083, ADR-0122) |
//! | [`program`] | one program of `os/user/bin/`, as an executable linked at `0h3000000` that uses them |
//! | [`objc_program`] | a Triune Objective-C module, as an executable that uses them |
//! | [`objc_c_program`] | a C program with its own copy of the C library and `libtobjc`, the runtime of Triune Objective-C (ADR-0031) |
//! | [`system_disk`] | the disk image: every program in `/bin`, the shared libraries in `/lib`, the devices in `/dev`, and the files of `os/root/` |
//! | [`mkfs::Fs`] | any file system image |
//!
//! The sources are read from the repository at run time, so that a change
//! to the C code needs no rebuild of this crate.

pub mod mkfs;

use std::collections::{BTreeSet, HashMap};
use std::fmt::Write as _;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::thread;

use tisa::exec::Executable;
use tisa::image::Image;
use tisa::map::Map;
use tricc::{Options, Stage};

/// The first address of the kernel region (spec §9.7).
pub const KERNEL_BASE: i128 = 39_366;
/// Where programs are linked: `0h3000000` (ADR-0028).
pub const USER_BASE: i128 = 1_162_261_467;
/// Where `libc` is linked: `0h3400000` (ADR-0083).
pub const LIBC_BASE: i128 = 1_219_657_095;
/// Where `libtobjc` is linked: `0h3500000`.
pub const LIBTOBJC_BASE: i128 = 1_234_006_002;
/// Where `libkit` is linked: `0h3600000`.
pub const LIBKIT_BASE: i128 = 1_248_354_909;
/// Where `libtisa` is linked: `0h3650000` (ADR-0122).
pub const LIBTISA_BASE: i128 = 1_251_012_114;
/// The programs that use no shared library: the first one, which must run
/// whatever is in `/lib`, and two that need nothing of the C library.
const STATIC: [&str; 3] = ["init", "true", "false"];
/// The one module of `os/user/lib/to` that is in `libtobjc`.
const SYSTEM: &str = "System";
/// The modules in `libtisa`, about the machine itself: few programs use them, and each
/// that uses a library promises memory for all of it. The others make `libkit`.
const ABOUT_TISA: [&str; 11] = [
    "Accounts",
    "TISA",
    "Explorer",
    "Circuit",
    "Objects",
    "Assembler",
    "Linker",
    "CSource",
    "CTree",
    "CParser",
    "CCompiler",
];
/// The most threads that compile programs: more would help little, and take memory.
const BUILDERS: usize = 6;
/// The blocks of the system disk, 3⁸ (ADR-0077): its programs, their names
/// and the documents take under half.
pub const DISK_BLOCKS: usize = 6561;

/// What `tos run --display` types first, so that the session is the Workspace:
/// Log Out ends the shell, and the machine with it (ADR-0067).
pub const WORKSPACE_SESSION: &str = "workspace && exit\n";
/// The inodes of the system disk.
pub const DISK_INODES: usize = 729;

/// The pseudo-terminals there can be at once (ADR-0089).
const PTYS: i64 = 8;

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

/// What `make` gives for each number below `count`, in order. Several threads share the
/// work.
fn each<T: Send + Sync>(
    count: usize,
    make: impl Fn(usize) -> Result<T, Vec<String>> + Sync,
) -> Result<Vec<T>, Vec<String>> {
    let next = AtomicUsize::new(0);
    let done: Vec<OnceLock<Result<T, Vec<String>>>> = (0..count).map(|_| OnceLock::new()).collect();
    let threads = thread::available_parallelism().map_or(1, |n| n.get().min(BUILDERS));
    thread::scope(|scope| {
        for _ in 0..threads.min(count) {
            scope.spawn(|| {
                loop {
                    let i = next.fetch_add(1, Ordering::Relaxed);
                    let Some(cell) = done.get(i) else { break };
                    let _ = cell.set(make(i));
                }
            });
        }
    });
    done.into_iter()
        .map(|cell| cell.into_inner().expect("a thread did it"))
        .collect()
}

/// The objects of the C files in `dir`.
fn c_objects(dir: &Path, include: &[PathBuf]) -> Result<Vec<tld::Input>, Vec<String>> {
    let files = files(dir, "c")?;
    each(files.len(), |i| object(&files[i], include))
}

/// Compiles C text, or assembles TAS text, named `name`, into an object.
fn object_from(name: &str, text: &str, include: &[PathBuf]) -> Result<tld::Input, Vec<String>> {
    let name = name.to_owned();
    let text = text.to_owned();
    let asm = if Path::new(&name).extension().is_some_and(|e| e == "c") {
        let options = Options {
            include_dirs: include.to_vec(),
            debug: true,
        };
        let out =
            tricc::compile(&name, &text, &options, Stage::Asm).map_err(|e| vec![e.to_string()])?;
        for w in &out.warnings {
            eprintln!("{w}");
        }
        out.text
    } else {
        text
    };
    let object = tricc::assemble_debug(&name, &asm)?;
    Ok(tld::Input { name, object })
}

/// A file of the tricc runtime: its support routines are in `rt.s`, and
/// floating point in [`tricc::FLOAT`].
fn runtime(name: &str) -> Result<tld::Input, Vec<String>> {
    let (_, text) = tricc::RUNTIME
        .iter()
        .find(|(n, _)| *n == name)
        .expect("a file of the runtime");
    object_from(&format!("<runtime>/{name}"), text, &[])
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
    kernel_with_map().map(|(image, _)| image)
}

/// As [`kernel`], with the names and the source lines of its code.
///
/// # Errors
///
/// As [`kernel`].
pub fn kernel_with_map() -> Result<(Image, Map), Vec<String>> {
    kernel_of(&os_dir().join("kernel"))
}

/// As [`kernel_with_map`], from the sources in `dir`: a changed copy of the kernel's,
/// as a test or a lesson needs.
///
/// # Errors
///
/// As [`kernel`].
pub fn kernel_of(dir: &Path) -> Result<(Image, Map), Vec<String>> {
    let mut inputs = vec![object(&dir.join("start.s"), &[])?];
    inputs.extend(c_objects(dir, &[])?);
    // Without floating point: the kernel uses none.
    inputs.push(runtime("rt.s")?);
    inputs.push(object(&dir.join("end.s"), &[])?);
    let linked = tld::link_at(&inputs, KERNEL_BASE).map_err(link_errors)?;
    let map = tld::debug_map(&inputs, &linked.bases);
    Ok((linked.image, map))
}

/// What `make` gives, made once in a process and cloned after: the
/// library objects are the same for every program a test builds.
fn once<T: Clone>(
    cell: &'static OnceLock<Result<T, Vec<String>>>,
    make: impl FnOnce() -> Result<T, Vec<String>>,
) -> Result<T, Vec<String>> {
    cell.get_or_init(make).clone()
}

/// The objects of the C library, without the start-up code.
fn c_library() -> Result<Vec<tld::Input>, Vec<String>> {
    static CELL: OnceLock<Result<Vec<tld::Input>, Vec<String>>> = OnceLock::new();
    once(&CELL, || {
        let lib = os_dir().join("user/lib");
        let include = vec![os_dir().join("user/include")];
        let mut inputs = vec![object(&lib.join("sys.s"), &[])?];
        inputs.extend(c_objects(&lib, &include)?);
        inputs.push(runtime("rt.s")?);
        inputs.push(runtime(tricc::FLOAT)?);
        Ok(inputs)
    })
}

/// The start-up code of a C program.
fn c_start() -> Result<tld::Input, Vec<String>> {
    object(&os_dir().join("user/lib/crt0.s"), &[])
}

/// The start-up code of a program that uses `libtobjc`.
fn objc_start() -> Result<tld::Input, Vec<String>> {
    object(&tobjc::runtime_dir().join(tobjc::START), &[])
}

/// The include directories of Triune Objective-C code: the C library's and `libtobjc`'s.
fn objc_include() -> Vec<PathBuf> {
    vec![os_dir().join("user/include"), tobjc::runtime_dir()]
}

/// The objects of the runtime of Triune Objective-C (ADR-0031): its C and
/// assembly sources, and the Foundation module, which `tobjc` compiles from
/// Triune Objective-C (ADR-0035).
fn objc_runtime() -> Result<Vec<tld::Input>, Vec<String>> {
    static CELL: OnceLock<Result<Vec<tld::Input>, Vec<String>>> = OnceLock::new();
    once(&CELL, || {
        let mut inputs: Vec<tld::Input> = tobjc::RUNTIME
            .iter()
            .map(|f| object(&tobjc::runtime_dir().join(f), &objc_include()))
            .collect::<Result<_, _>>()?;
        inputs.push(object_from(
            "Foundation.c",
            &tobjc::joined_lines(&tobjc::foundation().c),
            &objc_include(),
        )?);
        Ok(inputs)
    })
}

/// The selectors that the runtime and the Foundation use.
fn runtime_selectors() -> BTreeSet<String> {
    let mut selectors = tobjc::foundation().selectors.clone();
    selectors.extend(tobjc::RUNTIME_SELECTORS.iter().map(|&s| s.to_owned()));
    selectors
}

/// A shared library, and what a program that uses it must know.
#[derive(Clone, Debug)]
pub struct Shared {
    /// Its file and its symbols.
    pub library: tld::Library,
    /// The names and the source lines of its code.
    pub map: Map,
    /// The selectors it defines.
    selectors: BTreeSet<String>,
    /// Its extensions, which the program module lists.
    extensions: Vec<tobjc::ExtensionRef>,
}

/// The shared libraries, each of which uses those before it (ADR-0083):
///
/// | Library | Holds |
/// |---------|-------|
/// | `libc` | the C library and the routines of `tricc` |
/// | `libtobjc` | the runtime of Triune Objective-C, the Foundation and `System` |
/// | `libkit` | every other module of `os/user/lib/to` |
/// | `libtisa` | the modules about the machine itself: its instructions and gates |
///
/// # Errors
///
/// Returns the messages of the compilers, the assembler or the linker.
pub fn libraries() -> Result<Vec<Shared>, Vec<String>> {
    static CELL: OnceLock<Result<Vec<Shared>, Vec<String>>> = OnceLock::new();
    once(&CELL, make_libraries)
}

fn make_libraries() -> Result<Vec<Shared>, Vec<String>> {
    let link = |name: &str,
                inputs: &[tld::Input],
                base: i128,
                done: &[Shared],
                selectors: BTreeSet<String>,
                extensions: Vec<tobjc::ExtensionRef>| {
        let uses: Vec<&tld::Stub> = done.iter().map(|l| &l.library.stub).collect();
        let library = tld::link_library(name, inputs, base, &uses).map_err(link_errors)?;
        let (bases, _) = tld::layout_exec(inputs, base);
        Ok::<_, Vec<String>>(Shared {
            library,
            map: tld::debug_map(inputs, &bases),
            selectors,
            extensions,
        })
    };
    let mut done = vec![link(
        "libc",
        &c_library()?,
        LIBC_BASE,
        &[],
        BTreeSet::new(),
        Vec::new(),
    )?];

    let modules = objc_modules()?;
    let of = |library: &str| -> Vec<&ObjcModule> {
        modules
            .iter()
            .filter(|m| library_of(&m.name) == library)
            .collect()
    };
    for (name, base, mut inputs, mut selectors, mut extensions, modules) in [
        (
            "libtobjc",
            LIBTOBJC_BASE,
            objc_runtime()?,
            runtime_selectors(),
            tobjc::foundation().extensions.clone(),
            of("libtobjc"),
        ),
        (
            "libkit",
            LIBKIT_BASE,
            Vec::new(),
            BTreeSet::new(),
            Vec::new(),
            of("libkit"),
        ),
        (
            "libtisa",
            LIBTISA_BASE,
            Vec::new(),
            BTreeSet::new(),
            Vec::new(),
            of("libtisa"),
        ),
    ] {
        inputs.extend(each(modules.len(), |i| modules[i].object(&modules[i].out))?);
        for m in modules {
            selectors.extend(m.out.selectors.iter().cloned());
            extensions.extend(m.out.extensions.iter().cloned());
        }
        let given = given_selectors(&done);
        let text = tobjc::selector_module(&selectors, &given).map_err(|e| vec![e.to_string()])?;
        inputs.push(object_from("<selectors>.c", &text, &objc_include())?);
        let new = selectors.difference(&given).cloned().collect();
        done.push(link(name, &inputs, base, &done, new, extensions)?);
    }
    Ok(done)
}

/// The library that holds the module `name` of `os/user/lib/to`.
fn library_of(name: &str) -> &'static str {
    if name == SYSTEM {
        "libtobjc"
    } else if ABOUT_TISA.contains(&name) {
        "libtisa"
    } else {
        "libkit"
    }
}

/// The selectors that the libraries `uses` define.
fn given_selectors(uses: &[Shared]) -> BTreeSet<String> {
    uses.iter()
        .flat_map(|l| l.selectors.iter().cloned())
        .collect()
}

/// Puts the shared libraries in `/lib` of `fs`, which has no `/lib` yet.
///
/// # Errors
///
/// As [`libraries`], or returns the file system's message.
pub fn add_libraries(fs: &mut mkfs::Fs) -> Result<(), Vec<String>> {
    let err = |e: mkfs::FsError| vec![e.to_string()];
    fs.mkdir("/lib").map_err(err)?;
    for l in libraries()? {
        let path = format!("/lib/{}", l.library.stub.name);
        fs.add_file(&path, &l.library.file.to_octets())
            .map_err(err)?;
    }
    Ok(())
}

/// The program module: the selectors of `selectors` that the libraries
/// `uses` do not define, and the program's `extensions` with theirs
/// (ADR-0031, ADR-0032).
fn program_module(
    selectors: &BTreeSet<String>,
    uses: &[Shared],
    extensions: &[tobjc::ExtensionRef],
) -> Result<tld::Input, Vec<String>> {
    let mut all: Vec<tobjc::ExtensionRef> = uses
        .iter()
        .flat_map(|l| l.extensions.iter().cloned())
        .collect();
    all.extend_from_slice(extensions);
    let text = tobjc::program_module(selectors, &given_selectors(uses), &all)
        .map_err(|e| vec![e.to_string()])?;
    object_from("<program module>.c", &text, &objc_include())
}

/// A Triune Objective-C module compiled by `tobjc` with every method.
#[derive(Clone)]
struct ObjcModule {
    /// Its name.
    name: String,
    /// Its file name.
    file: String,
    /// Its source.
    text: String,
    /// What `tobjc` made of it.
    out: tobjc::Output,
}

impl ObjcModule {
    /// The C of `out`, what `tobjc` made of the module, as an object.
    fn object(&self, out: &tobjc::Output) -> Result<tld::Input, Vec<String>> {
        object_from(
            &format!("{}.c", self.name),
            &tobjc::joined_lines(&out.c),
            &objc_include(),
        )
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
    let name = path
        .file_stem()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_default();
    Ok(ObjcModule {
        name,
        file,
        text,
        out,
    })
}

/// The library modules of Triune Objective-C, `os/user/lib/to/M.to`
/// (ADR-0032), each after the modules it imports.
fn objc_modules() -> Result<Vec<ObjcModule>, Vec<String>> {
    static CELL: OnceLock<Result<Vec<ObjcModule>, Vec<String>>> = OnceLock::new();
    once(&CELL, make_objc_modules)
}

fn make_objc_modules() -> Result<Vec<ObjcModule>, Vec<String>> {
    let mut todo: Vec<PathBuf> = files(&os_dir().join("user/lib/to"), "to").unwrap_or_default();
    let mut done: Vec<ObjcModule> = Vec::new();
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
        let module = objc_module(&path, &interfaces)?;
        interfaces.insert(module.name.clone(), module.out.interface.clone());
        done.push(module);
    }
    Ok(done)
}

/// A C program at `path` that uses `libtobjc`, as an executable with its own
/// copy of the C library and the runtime, and no shared library. Used to test
/// the system, and the runtime with C written in the form `tobjc` emits.
///
/// # Errors
///
/// Returns the compiler's, assembler's or linker's messages.
pub fn objc_c_program(path: &Path) -> Result<Executable, Vec<String>> {
    let text = read(path)?;
    let mut inputs = vec![
        objc_start()?,
        object_from(&path.display().to_string(), &text, &objc_include())?,
    ];
    let assembly = path.with_extension("s");
    if assembly.exists() {
        inputs.push(object(&assembly, &[])?);
    }
    inputs.extend(c_library()?);
    inputs.extend(objc_runtime()?);
    let mut selectors = runtime_selectors();
    selectors.extend(tobjc::selectors_in_c(&text));
    let extensions = &tobjc::foundation().extensions;
    inputs.push(program_module(&selectors, &[], extensions)?);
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

/// The names of the programs of the desktop: each is a folder `NAME.app` in
/// `os/user/apps` (ADR-0106).
///
/// # Errors
///
/// Returns an error if the directory cannot be read.
pub fn app_names() -> Result<Vec<String>, Vec<String>> {
    let dir = os_dir().join("user/apps");
    let entries = fs::read_dir(&dir).map_err(|e| vec![format!("{}: {e}", dir.display())])?;
    let mut names: Vec<String> = entries
        .filter_map(Result::ok)
        .filter_map(|e| {
            e.file_name()
                .to_string_lossy()
                .strip_suffix(".app")
                .map(str::to_owned)
        })
        .collect();
    names.sort();
    Ok(names)
}

/// Program `name` of the desktop, as an executable.
///
/// # Errors
///
/// As [`program`].
pub fn app(name: &str) -> Result<Executable, Vec<String>> {
    objc_program(&app_source(name))
}

fn app_source(name: &str) -> PathBuf {
    os_dir().join(format!("user/apps/{name}.app/{name}.to"))
}

/// The objects of a program and the shared libraries it uses.
struct Parts {
    inputs: Vec<tld::Input>,
    uses: Vec<Shared>,
}

impl Parts {
    /// Those of a program made of `inputs`, without the sections it does not
    /// use.
    fn new(inputs: &[tld::Input], uses: Vec<Shared>) -> Self {
        let stubs: Vec<&tld::Stub> = uses.iter().map(|l| &l.library.stub).collect();
        let inputs = tld::collect_with(inputs, &stubs);
        Self { inputs, uses }
    }

    fn link(&self) -> Result<Executable, Vec<String>> {
        let stubs: Vec<&tld::Stub> = self.uses.iter().map(|l| &l.library.stub).collect();
        tld::link_exec_with(&self.inputs, USER_BASE, &stubs).map_err(link_errors)
    }

    /// The names and the source lines of the program's own code.
    fn map(&self) -> Map {
        let (bases, _) = tld::layout_exec(&self.inputs, USER_BASE);
        tld::debug_map(&self.inputs, &bases)
    }
}

/// Program `name` of `os/user/bin`, as an executable: `NAME.c` in Tri-C,
/// or `NAME.to` in Triune Objective-C; or the C program of `os/ports/NAME/`.
///
/// # Errors
///
/// Returns the compiler's, assembler's or linker's messages.
pub fn program(name: &str) -> Result<Executable, Vec<String>> {
    let objc = os_dir().join(format!("user/bin/{name}.to"));
    if objc.exists() {
        return objc_program(&objc);
    }
    c_program_parts(name)?.link()
}

/// Where the programs written for other systems are (ADR-0072).
fn ports() -> PathBuf {
    os_dir().join("ports")
}

/// The parts of the C program `name`: the one file of `os/user/bin/`, or
/// every file of `os/ports/NAME/`.
fn c_program_parts(name: &str) -> Result<Parts, Vec<String>> {
    let port = ports().join(name);
    let sources = if port.is_dir() {
        files(&port, "c")?
    } else {
        vec![os_dir().join(format!("user/bin/{name}.c"))]
    };
    c_parts(&sources, STATIC.contains(&name))
}

/// The parts of the C program of `sources`, with its own copy of the C library if it is
/// `alone`.
fn c_parts(sources: &[PathBuf], alone: bool) -> Result<Parts, Vec<String>> {
    let include = vec![os_dir().join("user/include")];
    let mut inputs = vec![c_start()?];
    for path in sources {
        inputs.push(object(path, &include)?);
    }
    let mut uses = Vec::new();
    if alone {
        inputs.extend(c_library()?);
    } else {
        uses.push(libraries()?.swap_remove(0));
    }
    Ok(Parts::new(&inputs, uses))
}

/// The C program of the files `sources`, compiled by `tricc` and linked with the shared C
/// library: what `cc` makes of them on Triune OS (ADR-0124).
///
/// # Errors
///
/// As [`program`].
pub fn c_program(sources: &[PathBuf]) -> Result<Executable, Vec<String>> {
    c_parts(sources, false)?.link()
}

/// The parts of program `name`.
fn program_parts(name: &str) -> Result<Parts, Vec<String>> {
    let objc = os_dir().join(format!("user/bin/{name}.to"));
    if objc.exists() {
        objc_program_parts(&objc)
    } else {
        c_program_parts(name)
    }
}

/// The objects that program `name` is linked from, without the sections
/// it does not use: what `tld::size_map` reads.
///
/// # Errors
///
/// As [`program`].
pub fn program_inputs(name: &str) -> Result<Vec<tld::Input>, Vec<String>> {
    Ok(program_parts(name)?.inputs)
}

/// The names and the source lines of program `name`, without those of the
/// shared libraries.
///
/// # Errors
///
/// As [`program`].
pub fn program_map(name: &str) -> Result<Map, Vec<String>> {
    Ok(program_parts(name)?.map())
}

/// The Triune Objective-C module at `path`, as an executable: compiled by
/// `tobjc` to C, then linked with the shared libraries, `libkit` only if it
/// imports a module of it, and the program module of its selectors and
/// extensions (ADR-0031, ADR-0032, ADR-0083). It keeps only the methods whose
/// selectors the program or the modules it imports name (ADR-0040). Built
/// once per source.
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
    objc_program_parts(path)?.link()
}

/// The parts of the program whose module is at `path`.
fn objc_program_parts(path: &Path) -> Result<Parts, Vec<String>> {
    let modules = objc_modules()?;
    let interfaces: HashMap<String, String> = modules
        .iter()
        .map(|m| (m.name.clone(), m.out.interface.clone()))
        .collect();
    let main = objc_module(path, &interfaces)?;
    // What it imports, directly or not.
    let mut compiled = vec![&main.out];
    let mut next = 0;
    while next < compiled.len() {
        for name in &compiled[next].imports {
            if let Some(m) = modules.iter().find(|m| m.name == *name)
                && !compiled.iter().any(|&o| std::ptr::eq(o, &raw const m.out))
            {
                compiled.push(&m.out);
            }
        }
        next += 1;
    }
    // The libraries of these modules, and those that they use in turn.
    let mut uses = libraries()?;
    while uses.len() > 2
        && !modules.iter().any(|m| {
            uses.last()
                .is_some_and(|l| l.library.stub.name == library_of(&m.name))
                && compiled.iter().any(|&o| std::ptr::eq(o, &raw const m.out))
        })
    {
        uses.pop();
    }
    // The selectors that these modules name, and the program again with only
    // their methods (ADR-0040).
    compiled.push(tobjc::foundation());
    let keep = tobjc::named_selectors(&compiled);
    let loader = tobjc::interface::from_map(&interfaces);
    let out = tobjc::compile_keeping(&main.file, &main.text, &loader, Some(&keep))
        .map_err(|e| vec![e])?;
    let inputs = [
        objc_start()?,
        main.object(&out)?,
        program_module(&out.selectors, &uses, &out.extensions)?,
    ];
    Ok(Parts::new(&inputs, uses))
}

/// The system disk: every program in `/bin`, `/bin/[` as a second name of
/// `/bin/test`, the shared libraries in `/lib`, `/dev/console`, `/dev/screen`, `/dev/pointer`, `/dev/null`,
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
    system_disk_with_maps(seconds).map(|(disk, _)| disk)
}

/// `disk`, a system disk, with no password for `root`, so that `su` asks nothing: for
/// tests, whose keys all come at once.
///
/// # Panics
///
/// If `root` has a password on it.
#[must_use]
pub fn without_password(mut disk: Vec<u8>) -> Vec<u8> {
    replace_text(&mut disk, "root:!:::::::\n", "root:::::::: \n");
    disk
}

/// `disk`, a system disk, on which `describe` reads the windows without a question: for
/// tests that look at what programs show.
///
/// # Panics
///
/// If the disk has no such line.
#[must_use]
pub fn trusting_readers(mut disk: Vec<u8>) -> Vec<u8> {
    replace_text(&mut disk, "readers ask\n", "readers any\n");
    disk
}

/// Puts `new` in place of the first `old` on a disk, in whatever file it is.
///
/// # Panics
///
/// If there is no `old`, or `new` is not as long.
pub fn replace_text(disk: &mut [u8], old: &str, new: &str) {
    let octets = |s: &str| s.bytes().flat_map(|b| [b, 0]).collect::<Vec<u8>>();
    let (old, new) = (octets(old), octets(new));
    let at = disk.windows(old.len()).position(|w| w == old);
    let at = at.expect("the text is on the disk");
    disk[at..at + old.len()].copy_from_slice(&new);
}

/// The maps of programs, each with the path of its file on the disk.
pub type Maps = Vec<(String, Map)>;

/// As [`system_disk_at`], with the maps of the programs and libraries on it.
///
/// # Errors
///
/// As [`system_disk`].
pub fn system_disk_with_maps(seconds: i64) -> Result<(Vec<u8>, Maps), Vec<String>> {
    let mut maps = Maps::new();
    for l in libraries()? {
        maps.push((format!("/lib/{}", l.library.stub.name), l.map));
    }
    let disk = make_disk(seconds, &mut maps)?;
    Ok((disk, maps))
}

/// A program ready to run, and its map.
type Linked = (Executable, Map);

/// The `programs` of `/bin` and the `apps`, in this order. Each is compiled on its own,
/// so several threads share the work.
fn linked(programs: &[String], apps: &[String]) -> Result<Vec<Linked>, Vec<String>> {
    // What all of them need, before any thread waits for it.
    libraries()?;
    let count = programs.len() + apps.len();
    let build = |i: usize| -> Result<Linked, Vec<String>> {
        let (name, parts) = if let Some(name) = programs.get(i) {
            (name, program_parts(name))
        } else {
            let name = &apps[i - programs.len()];
            (name, objc_program_parts(&app_source(name)))
        };
        let linked = parts.and_then(|parts| Ok((parts.link()?, parts.map())));
        linked.map_err(|mut e| {
            e.insert(0, format!("program {name}:"));
            e
        })
    };
    each(count, build)
}

fn make_disk(seconds: i64, maps: &mut Maps) -> Result<Vec<u8>, Vec<String>> {
    let programs = program_names()?;
    let apps = app_names()?;
    let mut linked = linked(&programs, &apps)?.into_iter();
    // The next program, whose map is kept.
    let mut next = |path: &str| {
        let (executable, map) = linked.next().expect("one for each name");
        maps.push((path.to_owned(), map));
        executable
    };
    let mut fs = mkfs::Fs::new(DISK_BLOCKS, DISK_INODES);
    fs.set_time(seconds);
    let err = |e: mkfs::FsError| vec![e.to_string()];
    // These are the session's, whose user `login` makes their owner (ADR-0125).
    for (path, major) in [("/dev/console", 1), ("/dev/screen", 2), ("/dev/pointer", 3)] {
        let device = fs.add_device(path, major).map_err(err)?;
        fs.set_owner(device, 1000, 0);
        fs.set_mode(device, 0o600);
    }
    fs.add_device("/dev/null", 4).map_err(err)?;
    let processes = fs.add_device("/dev/processes", 8).map_err(err)?;
    fs.set_mode(processes, 0o444);
    let network = fs.add_device("/dev/network", 9).map_err(err)?;
    fs.set_mode(network, 0o644);
    fs.add_device("/dev/trace", 10).map_err(err)?;
    add_terminals(&mut fs).map_err(err)?;
    let tmp = fs.mkdir("/tmp").map_err(err)?;
    fs.set_mode(tmp, 0o1777);
    // The user of the session, whose line is in /etc/passwd (ADR-0086).
    let home = fs.mkdir("/home/me").map_err(err)?;
    fs.set_owner(home, 1000, 1000);
    fs.set_mode(home, 0o700);
    add_libraries(&mut fs)?;
    for name in programs {
        let path = format!("/bin/{name}");
        let exec = next(&path);
        let file = fs.add_file(&path, &exec.to_octets()).map_err(err)?;
        if name == "su" || name == "passwd" {
            fs.set_mode(file, 0o4755);
        }
        if let Some(page) = manual_page(&name)? {
            fs.add_file(&format!("/usr/share/man/{name}"), page.as_bytes())
                .map_err(err)?;
        }
    }
    for name in apps {
        let bundle = format!("/apps/{name}.app");
        let path = format!("{bundle}/{name}");
        let exec = next(&path);
        fs.add_file(&path, &exec.to_octets()).map_err(err)?;
        for part in ["Info", "Icon"] {
            let path = os_dir().join(format!("user{bundle}/{part}"));
            let data =
                std::fs::read(&path).map_err(|e| vec![format!("{}: {e}", path.display())])?;
            fs.add_file(&format!("{bundle}/{part}"), &data)
                .map_err(err)?;
        }
        if let Some(page) = manual_page(&name)? {
            fs.add_file(&format!("/usr/share/man/{name}"), page.as_bytes())
                .map_err(err)?;
        }
    }
    fs.add_link("/bin/[", "/bin/test").map_err(err)?;
    fs.add_symlink("/bin/paint", "/apps/Paint.app/Paint")
        .map_err(err)?;
    add_documents(&mut fs)?;
    add_tree(&mut fs, &os_dir().join("root"), "")?;
    for name in port_names() {
        add_tree(&mut fs, &ports().join(name).join("root"), "")?;
    }
    add_names(&mut fs, maps).map_err(err)?;
    add_link_files(&mut fs)?;
    add_headers(&mut fs)?;
    fs.image().map_err(err)
}

/// Adds what a C program is linked with on Triune OS (ADR-0123): `/usr/lib/crt0.tob`, its
/// start, and `/usr/lib/libc.sym`, the names of the C library and their addresses.
///
/// # Errors
///
/// As [`libraries`], or returns the file system's message.
pub fn add_link_files(fs: &mut mkfs::Fs) -> Result<(), Vec<String>> {
    let err = |e: mkfs::FsError| vec![e.to_string()];
    let start = c_start()?.object.to_text("");
    fs.add_file("/usr/lib/crt0.tob", start.as_bytes())
        .map_err(err)?;
    let library = &libraries()?[0].library.stub;
    let path = format!("/usr/lib/{}.sym", library.name);
    fs.add_file(&path, library.to_string().as_bytes())
        .map_err(err)?;
    Ok(())
}

/// Adds the headers of the C library and of the compiler in `/usr/include`, for `cc`
/// (ADR-0124).
///
/// # Errors
///
/// Returns the file system's message.
pub fn add_headers(fs: &mut mkfs::Fs) -> Result<(), Vec<String>> {
    let own = os_dir().join("user/include");
    add_tree(fs, &own, "/usr/include")?;
    // Those of the compiler that the library does not have.
    for path in files(&os_dir().join("../tricc/include"), "h")? {
        let name = path.file_name().expect("a name").to_string_lossy();
        if !own.join(&*name).exists() {
            fs.add_file(&format!("/usr/include/{name}"), read(&path)?.as_bytes())
                .map_err(|e| vec![e.to_string()])?;
        }
    }
    Ok(())
}

/// Adds the names of the functions of `maps` in `/usr/lib/names`, for `profile`
/// (ADR-0121): a file for each program or library, by the 15 octets of its name that the
/// kernel keeps, with lines of an address and a name in order.
///
/// # Errors
///
/// Returns an error if there is no room.
pub fn add_names(fs: &mut mkfs::Fs, maps: &Maps) -> Result<(), mkfs::FsError> {
    for (path, map) in maps {
        let name = path.rsplit('/').next().unwrap_or(path);
        let name = &name[..name.len().min(15)];
        let mut text = String::new();
        // A function begins a line of the source, and data does not.
        let mut lines = map.lines.iter().map(|l| l.addr).peekable();
        for s in &map.symbols {
            while lines.next_if(|&l| l < s.addr).is_some() {}
            if lines.peek() == Some(&s.addr) {
                let _ = writeln!(text, "{} {}", s.addr, s.name);
            }
        }
        fs.add_file(&format!("/usr/lib/names/{name}"), text.as_bytes())?;
    }
    Ok(())
}

/// The manual page of a program of `os/user/bin` or `os/user/apps`: the comment at the head of its
/// source, without the references to decisions (ADR-0092). The ports bring
/// theirs in their `root/usr/share/man`, and give `None` here.
///
/// # Errors
///
/// Returns an error if the source cannot be read or has no such comment.
pub fn manual_page(name: &str) -> Result<Option<String>, Vec<String>> {
    let user = os_dir().join("user");
    let Some(path) = [
        format!("bin/{name}.to"),
        format!("bin/{name}.c"),
        format!("apps/{name}.app/{name}.to"),
    ]
    .into_iter()
    .map(|file| user.join(file))
    .find(|p| p.exists()) else {
        return Ok(None);
    };
    let source = fs::read_to_string(&path).map_err(|e| vec![format!("{}: {e}", path.display())])?;
    let page = head_comment(&source);
    if page.is_empty() {
        return Err(vec![format!("{}: no comment at its head", path.display())]);
    }
    Ok(Some(page))
}

/// The text of the comment that begins `source`, made of lines with `//` or of
/// one `/* … */`.
fn head_comment(source: &str) -> String {
    let mut text = String::new();
    if let Some((comment, _)) = source.strip_prefix("/*").and_then(|s| s.split_once("*/")) {
        for line in comment.lines() {
            text.push_str(line.trim());
            text.push('\n');
        }
    } else {
        for line in source.lines().map_while(|l| l.strip_prefix("//")) {
            text.push_str(line.strip_prefix(' ').unwrap_or(line).trim_end());
            text.push('\n');
        }
    }
    without_decisions(&text)
}

/// `text` without its references `(ADR-0092)`.
fn without_decisions(text: &str) -> String {
    let mut out = String::new();
    let mut rest = text;
    while let Some(at) = rest.find('(') {
        let inside = &rest[at + 1..];
        match inside.find(')') {
            Some(end) if inside.starts_with("ADR-") => {
                out.push_str(rest[..at].trim_end());
                rest = &inside[end + 1..];
            }
            _ => {
                out.push_str(&rest[..=at]);
                rest = inside;
            }
        }
    }
    out.push_str(rest);
    out
}

/// Adds `/dev/tty`, `/dev/ptmx` and the slaves in `/dev/pts` (ADR-0089).
///
/// # Errors
///
/// Returns an error if the disk has no room for them.
pub fn add_terminals(fs: &mut mkfs::Fs) -> Result<(), mkfs::FsError> {
    fs.add_device("/dev/tty", 5)?;
    fs.add_device("/dev/ptmx", 6)?;
    fs.mkdir("/dev/pts")?;
    for n in 0..PTYS {
        fs.add_device_at(&format!("/dev/pts/{n}"), 7, n)?;
    }
    Ok(())
}

/// Where the documents of the repository are on the system disk.
const DOCUMENTS: &str = "/usr/share/doc/triune";

/// Whether a path is that of a document in Markdown.
fn is_markdown(path: &str) -> bool {
    Path::new(path).extension().is_some_and(|e| e == "md")
}

/// Adds the documents that Librarian shows, at the paths that they have in the
/// repository, so that their links lead from one to another. `Contents` has a line
/// for each, and for each page of the manual: a section, a path and a title, with
/// tabs between them.
///
/// # Errors
///
/// Returns why a document cannot be read or has no room.
pub fn add_documents(fs: &mut mkfs::Fs) -> Result<(), Vec<String>> {
    let root = os_dir().join("..");
    let sections: [(&str, &[&str]); 5] = [
        (
            "Learn",
            &[
                "README.md",
                "docs/README.md",
                "docs/tutorial",
                "docs/foundations",
                "docs/architecture",
                "docs/glossary.md",
                "CONTRIBUTING.md",
            ],
        ),
        ("Specification", &["spec"]),
        ("Triune OS", &["os"]),
        ("Languages", &["tobjc", "tricc", "tas", "tld"]),
        ("Decisions", &["docs/adr"]),
    ];
    let mut contents = String::new();
    for (section, places) in sections {
        for place in places {
            let mut files = vec![(*place).to_owned()];
            if !is_markdown(place) {
                files = fs::read_dir(root.join(place))
                    .map_err(|e| vec![format!("{place}: {e}")])?
                    .filter_map(Result::ok)
                    .map(|e| format!("{place}/{}", e.file_name().to_string_lossy()))
                    .filter(|p| is_markdown(p))
                    .collect();
                // The one that says what is in a folder comes first.
                files.sort_by_key(|p| (!p.ends_with("/README.md"), p.clone()));
            }
            for file in files {
                let text = fs::read_to_string(root.join(&file))
                    .map_err(|e| vec![format!("{file}: {e}")])?;
                fs.add_file(&format!("{DOCUMENTS}/{file}"), text.as_bytes())
                    .map_err(|e| vec![e.to_string()])?;
                let title = text
                    .lines()
                    .find_map(|l| l.strip_prefix("# "))
                    .unwrap_or(&file)
                    .replace('`', "");
                let _ = writeln!(contents, "{section}\t{file}\t{title}");
            }
        }
    }
    let mut names = program_names()?;
    names.extend(app_names()?);
    names.sort();
    for name in names {
        if manual_page(&name)?.is_some() {
            let _ = writeln!(contents, "Manual\t/usr/share/man/{name}\t{name}");
        }
    }
    fs.add_file(&format!("{DOCUMENTS}/Contents"), contents.as_bytes())
        .map_err(|e| vec![e.to_string()])?;
    Ok(())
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
            let file = fs
                .add_file(&target, &data)
                .map_err(|e| vec![e.to_string()])?;
            if target == "/etc/shadow" {
                fs.set_mode(file, 0o600); // the passwords (ADR-0093)
            }
        }
    }
    Ok(())
}
