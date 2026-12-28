//! Maps of programs for a debugger (spec §12.8): which name and which source
//! line an address belongs to. A map is a file beside the program; the
//! machine never sees it.

use core::fmt;
use std::fmt::Write as _;

use crate::notation::parse_int;

/// The first line of every map.
pub const HEADER: &str = "TRIUNE-MAP 1";

/// A label of a linked program.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Symbol {
    /// Its address.
    pub addr: i128,
    /// Its name.
    pub name: String,
    /// Of a local one, the index in [`Map::files`] of the first file of its
    /// object, if that has any. Several files may have local labels of a name.
    pub file: Option<usize>,
}

/// Where the lines of a stretch of code begin.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Line {
    /// The address of the first instruction.
    pub addr: i128,
    /// The index of the file in [`Map::files`].
    pub file: usize,
    /// The line, from 1, or 0 for code without a known source.
    pub line: u32,
}

/// The names and lines of a linked program.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Map {
    /// The labels, sorted by address.
    pub symbols: Vec<Symbol>,
    /// The source files.
    pub files: Vec<String>,
    /// The lines, sorted by address; each lasts until the next one.
    pub lines: Vec<Line>,
}

/// The name of a file as one word: blanks, `#`, `%` and all that is not
/// printable ASCII are written as `%` and two hexadecimal digits (spec §12.2).
#[must_use]
pub fn file_word(name: &str) -> String {
    let mut out = String::new();
    for b in name.bytes() {
        if b.is_ascii_graphic() && b != b'#' && b != b'%' {
            out.push(b.into());
        } else {
            let _ = write!(out, "%{b:02X}");
        }
    }
    out
}

/// The name of a file from its word.
///
/// # Errors
///
/// Returns a message if a `%` is not followed by two hexadecimal digits, or
/// the octets are no UTF-8.
pub fn file_name(word: &str) -> Result<String, String> {
    let wrong = || format!("{word:?} is not the name of a file");
    let mut out = Vec::new();
    let mut rest = word.bytes();
    while let Some(b) = rest.next() {
        if b == b'%' {
            let mut digit = || {
                let d = char::from(rest.next()?).to_digit(16)?;
                u8::try_from(d).ok()
            };
            let (high, low) = (digit(), digit());
            out.push(high.zip(low).map(|(h, l)| h * 16 + l).ok_or_else(wrong)?);
        } else {
            out.push(b);
        }
    }
    String::from_utf8(out).map_err(|_| wrong())
}

impl Map {
    /// Reads the text of a map.
    ///
    /// # Errors
    ///
    /// Returns a message with the line of the first error.
    pub fn parse(text: &str) -> Result<Self, String> {
        let mut map = Self::default();
        let mut lines = text.lines().enumerate();
        if lines.next().map(|(_, l)| l.trim_end()) != Some(HEADER) {
            return Err(format!("expected the header {HEADER:?}"));
        }
        for (i, line) in lines {
            let words: Vec<&str> = line.split_whitespace().collect();
            let at = |m: String| format!("line {}: {m}", i + 1);
            let number = |w: &str| parse_int(w).map_err(|e| at(format!("{w:?}: {e}")));
            match words[..] {
                [] => {}
                ["symbol", addr, name] => map.symbols.push(Symbol {
                    addr: number(addr)?,
                    name: name.to_owned(),
                    file: None,
                }),
                ["symbol", addr, name, file] => map.symbols.push(Symbol {
                    addr: number(addr)?,
                    name: name.to_owned(),
                    file: Some(usize::try_from(number(file)?).unwrap_or(usize::MAX)),
                }),
                ["file", name] => map.files.push(file_name(name).map_err(at)?),
                ["line", addr, file, line] => {
                    let file = usize::try_from(number(file)?).unwrap_or(usize::MAX);
                    let line = u32::try_from(number(line)?);
                    let (true, Ok(line)) = (file < map.files.len(), line) else {
                        return Err(at("there is no such file or line".to_owned()));
                    };
                    map.lines.push(Line {
                        addr: number(addr)?,
                        file,
                        line,
                    });
                }
                _ => return Err(at(format!("{line:?} is no line of a map"))),
            }
        }
        let files = map.files.len();
        if map
            .symbols
            .iter()
            .any(|s| s.file.is_some_and(|f| f >= files))
        {
            return Err("a symbol names a file that is not there".to_owned());
        }
        map.symbols.sort();
        map.lines.sort();
        Ok(map)
    }

    /// The label at or below `addr`, and how far `addr` is from it.
    #[must_use]
    pub fn symbol(&self, addr: i128) -> Option<(&str, i128)> {
        let i = self.symbols.partition_point(|s| s.addr <= addr);
        // Of several at one address, the first by name.
        let at = self.symbols[..i].last()?.addr;
        let first = self.symbols.partition_point(|s| s.addr < at);
        Some((&self.symbols[first].name, addr - at))
    }

    /// The address of a label. A local name that several files have gives the
    /// lowest.
    #[must_use]
    pub fn address(&self, name: &str) -> Option<i128> {
        self.symbols.iter().find(|s| s.name == name).map(|s| s.addr)
    }

    /// The address of a label as the code of `file` means it: its own local
    /// one, or else the global one.
    #[must_use]
    pub fn address_in(&self, name: &str, file: &str) -> Option<i128> {
        let of_name = || self.symbols.iter().filter(|s| s.name == name);
        of_name()
            .find(|s| s.file.is_some_and(|f| self.files[f] == file))
            .or_else(|| of_name().find(|s| s.file.is_none()))
            .map(|s| s.addr)
    }

    /// The source file and line of the instruction at `addr`.
    #[must_use]
    pub fn line(&self, addr: i128) -> Option<(&str, u32)> {
        let i = self.lines.partition_point(|l| l.addr <= addr);
        let l = self.lines[..i].last()?;
        (l.line > 0).then(|| (self.files[l.file].as_str(), l.line))
    }

    /// The addresses where the code of the first line at or after `line` that has
    /// any begins, and that line. `file` is the end of a path.
    #[must_use]
    pub fn addresses(&self, file: &str, line: u32) -> Option<(u32, Vec<i128>)> {
        let is_it = |name: &str| {
            name.strip_suffix(file)
                .is_some_and(|before| before.is_empty() || before.ends_with('/'))
        };
        let here = |l: &&Line| l.line >= line && is_it(&self.files[l.file]);
        let first = self.lines.iter().filter(here).map(|l| l.line).min()?;
        let of_it = |l: &&Line| l.line == first && is_it(&self.files[l.file]);
        Some((
            first,
            self.lines.iter().filter(of_it).map(|l| l.addr).collect(),
        ))
    }
}

impl fmt::Display for Map {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        writeln!(f, "{HEADER}")?;
        for Symbol { addr, name, file } in &self.symbols {
            write!(f, "symbol {addr} {name}")?;
            match file {
                Some(file) => writeln!(f, " {file}")?,
                None => writeln!(f)?,
            }
        }
        for name in &self.files {
            writeln!(f, "file {}", file_word(name))?;
        }
        for l in &self.lines {
            writeln!(f, "line {} {} {}", l.addr, l.file, l.line)?;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_map_is_read_as_it_is_written() {
        let map = Map {
            symbols: [(-3, "low", Some(1)), (30, "a", None), (30, "low", Some(0))]
                .map(|(addr, name, file)| Symbol {
                    addr,
                    name: name.into(),
                    file,
                })
                .into(),
            files: vec!["/x y/é#1%.c".into(), "lib/b.c".into()],
            lines: vec![
                Line {
                    addr: 30,
                    file: 1,
                    line: 7,
                },
                Line {
                    addr: 36,
                    file: 0,
                    line: 9,
                },
                Line {
                    addr: 42,
                    file: 1,
                    line: 7,
                },
                Line {
                    addr: 48,
                    file: 0,
                    line: 0,
                },
            ],
        };
        let text = map.to_string();
        assert!(text.contains("\nfile /x%20y/%C3%A9%231%25.c\n"), "{text}");
        assert_eq!(Map::parse(&text).unwrap(), map);
        assert_eq!(map.symbol(35), Some(("a", 5)));
        assert_eq!(map.symbol(-4), None);
        assert_eq!(map.address("low"), Some(-3));
        assert_eq!(map.address_in("low", "/x y/é#1%.c"), Some(30));
        assert_eq!(map.address_in("a", "lib/b.c"), Some(30));
        assert_eq!(map.address_in("low", "c.c"), None);
        assert_eq!(map.line(29), None);
        assert_eq!(map.line(39), Some(("/x y/é#1%.c", 9)));
        assert_eq!(map.line(100), None);
        assert_eq!(map.addresses("b.c", 5), Some((7, vec![30, 42])));
        assert_eq!(map.addresses("ib/b.c", 5), None);
        assert_eq!(map.addresses("b.c", 8), None);
    }

    #[test]
    fn what_is_no_map() {
        for text in [
            "",
            "TRIUNE-MAP 2",
            "TRIUNE-MAP 1\nline 3 0 1",
            "TRIUNE-MAP 1\nfile a%4",
            "TRIUNE-MAP 1\nfile a%FF",
            "TRIUNE-MAP 1\nfile a\nline 3 0 -1",
            "TRIUNE-MAP 1\nsymbol x y",
            "TRIUNE-MAP 1\nsymbol 3 y 0",
            "TRIUNE-MAP 1\nother",
        ] {
            assert!(Map::parse(text).is_err(), "{text:?}");
        }
    }
}
