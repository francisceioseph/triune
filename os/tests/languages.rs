//! Programs are written in `TObjC` unless they are critical (ADR-0101).

use std::fs;
use std::path::Path;

/// The programs that may be in C. The list is closed: another needs an ADR.
/// `awk` is here until its version in `TObjC` replaces it (ADR-0097).
const IN_C: [&str; 9] = [
    "awk", "false", "fault", "init", "login", "passwd", "spin", "su", "true",
];

#[test]
fn only_critical_programs_are_in_c() {
    let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join("user/bin");
    let mut found: Vec<String> = fs::read_dir(folder)
        .expect("os/user/bin")
        .map(|entry| entry.expect("an entry").path())
        .filter(|path| path.extension().is_some_and(|e| e == "c"))
        .map(|path| path.file_stem().unwrap().to_string_lossy().into_owned())
        .collect();
    found.sort();
    assert_eq!(found, IN_C, "programs in C are a closed list: see ADR-0101");
}
