//! Types at a program as a person does, in the tests that run one.

use std::cell::{Cell, RefCell};
use std::io::{self, Write};
use std::rc::Rc;

use tvm::device::{Arrival, Input};

/// Output that a test can read while the machine runs.
#[derive(Clone, Default)]
pub struct SharedOutput(pub Rc<RefCell<Vec<u8>>>);

impl Write for SharedOutput {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        self.0.borrow_mut().extend_from_slice(buf);
        Ok(buf.len())
    }
    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

/// Keys typed as a person types them: each part arrives whole once the
/// output, since the previous part arrived, shows its marker, and the
/// program has had a moment to read keys. With the marker "$ ", a part is
/// a line typed at the shell's prompt, which the shell's line editor and
/// not the kernel sees.
pub struct AtMarkers {
    parts: Vec<(Vec<u8>, Vec<u8>)>,
    part: usize,
    at: usize,
    output: SharedOutput,
    clock: Rc<Cell<u64>>,
    /// Where the output stood when the previous part arrived.
    from: usize,
    /// When the marker of the current part was first seen.
    seen: Option<u64>,
}

impl AtMarkers {
    /// Types `parts`, each `(marker, keys)`, to the program that writes to
    /// `output`. The clock it returns counts the machine's steps, and whoever
    /// runs the machine sets it.
    pub fn new(parts: &[(&str, &[u8])], output: &SharedOutput) -> (Self, Rc<Cell<u64>>) {
        let clock = Rc::new(Cell::new(0));
        let typed = AtMarkers {
            parts: parts
                .iter()
                .map(|(m, k)| (m.as_bytes().to_vec(), k.to_vec()))
                .collect(),
            part: 0,
            at: 0,
            output: output.clone(),
            clock: Rc::clone(&clock),
            from: 0,
            seen: None,
        };
        (typed, clock)
    }

    /// Whether the marker shows in the output since `from`. Each call
    /// searches only what is new, and moves `from` on.
    fn marked(&mut self) -> bool {
        let out = self.output.0.borrow();
        let marker = &self.parts[self.part].0;
        let start = self.from.min(out.len());
        let found = out[start..]
            .windows(marker.len())
            .any(|w| w == marker.as_slice());
        self.from = out.len().saturating_sub(marker.len() - 1).max(start);
        found
    }
}

impl Input for AtMarkers {
    fn next(&mut self, _wait: bool) -> io::Result<Arrival> {
        if self.part >= self.parts.len() {
            return Ok(Arrival::End);
        }
        if self.at == 0 {
            if self.seen.is_none() && self.marked() {
                self.seen = Some(self.clock.get());
            }
            match self.seen {
                Some(when) if self.clock.get() >= when + 200_000 => {}
                _ => return Ok(Arrival::NotYet),
            }
        }
        let keys = &self.parts[self.part].1;
        self.at += 1;
        let octet = keys[self.at - 1];
        if self.at == keys.len() {
            self.part += 1;
            self.at = 0;
            self.seen = None;
            self.from = self.output.0.borrow().len();
        }
        Ok(Arrival::Octet(octet))
    }
}
