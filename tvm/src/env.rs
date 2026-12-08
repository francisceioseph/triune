//! Execution environments: who services `ECALL` (spec §9.4).
//!
//! The [`Environment`] trait decouples the machine from the services it
//! offers. [`MinimalEnv`] is the minimal environment of spec chapter 9; it
//! is generic over its standard streams, so tests can run programs against
//! in-memory buffers instead of the process's stdin and stdout.

use std::io::{self, Read, Write};

use tisa::semantics::wrap_binary;
use tisa::{Reg, Tryte, Word};

use crate::bus::Bus;
use crate::hart::Registers;

/// What the machine does after an environment call.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Control {
    /// Continue at the instruction after the `ECALL`.
    Continue,
    /// Stop, with this host exit status.
    Exit(u8),
}

/// Services environment calls.
pub trait Environment {
    /// Services one `ECALL`, reading and writing the caller's registers and memory.
    ///
    /// # Errors
    ///
    /// Returns a host I/O error that the program cannot be told about; the
    /// machine stops.
    fn ecall(&mut self, regs: &mut Registers, bus: &mut impl Bus) -> io::Result<Control>;
}

/// Service numbers, passed in `a5` (spec §9.4).
pub mod service {
    /// `exit(status)`.
    pub const EXIT: i64 = 1;
    /// `write(fd, address, count)`.
    pub const WRITE: i64 = 2;
    /// `read(fd, address, count)`.
    pub const READ: i64 = 3;
}

/// Error results, returned in `a0` (spec §9.4). The values are Linux's.
pub mod errno {
    /// The descriptor is not valid for this service.
    pub const EBADF: i64 = -9;
    /// The buffer is not entirely inside RAM.
    pub const EFAULT: i64 = -14;
    /// A negative count, or a tryte that is not an octet.
    pub const EINVAL: i64 = -22;
    /// No service has this number.
    pub const ENOSYS: i64 = -38;
}

/// The minimal environment of spec §9.1: `exit`, `write` and `read` on the
/// three standard streams.
#[derive(Debug)]
pub struct MinimalEnv<I, O, E> {
    stdin: I,
    stdout: O,
    stderr: E,
}

impl MinimalEnv<io::Stdin, io::Stdout, io::Stderr> {
    /// The environment connected to the process's standard streams.
    #[must_use]
    pub fn stdio() -> Self {
        Self::new(io::stdin(), io::stdout(), io::stderr())
    }
}

impl<I, O, E> MinimalEnv<I, O, E> {
    /// The environment with the given standard input, output and error.
    pub const fn new(stdin: I, stdout: O, stderr: E) -> Self {
        Self {
            stdin,
            stdout,
            stderr,
        }
    }

    /// Returns the three streams.
    pub fn into_inner(self) -> (I, O, E) {
        (self.stdin, self.stdout, self.stderr)
    }
}

/// The addresses of a buffer, or `EFAULT` if any of them is unbacked.
fn buffer(bus: &impl Bus, start: Word, count: i64) -> Result<Vec<Word>, i64> {
    // The loop stops at the first unbacked address, so it never runs past RAM.
    (0..count)
        .map(|i| {
            let addr = start.wrapping_add(i);
            if bus.is_backed(addr) {
                Ok(addr)
            } else {
                Err(errno::EFAULT)
            }
        })
        .collect()
}

impl<I: Read, O: Write, E: Write> MinimalEnv<I, O, E> {
    fn write(&mut self, regs: &Registers, bus: &impl Bus) -> io::Result<i64> {
        let (fd, start, count) = (
            regs.get(Reg::A0).value(),
            regs.get(Reg::A1),
            regs.get(Reg::A2).value(),
        );
        let stream: &mut dyn Write = match fd {
            1 => &mut self.stdout,
            2 => &mut self.stderr,
            _ => return Ok(errno::EBADF),
        };
        if count < 0 {
            return Ok(errno::EINVAL);
        }
        let addrs = match buffer(bus, start, count) {
            Ok(addrs) => addrs,
            Err(e) => return Ok(e),
        };
        let mut octets = Vec::with_capacity(addrs.len());
        for addr in addrs {
            let t = bus.read(addr).expect("checked above").value();
            match u8::try_from(t) {
                Ok(octet) => octets.push(octet),
                Err(_) => return Ok(errno::EINVAL),
            }
        }
        stream.write_all(&octets)?;
        stream.flush()?;
        Ok(count)
    }

    fn read(&mut self, regs: &Registers, bus: &mut impl Bus) -> io::Result<i64> {
        let (fd, start, count) = (
            regs.get(Reg::A0).value(),
            regs.get(Reg::A1),
            regs.get(Reg::A2).value(),
        );
        if fd != 0 {
            return Ok(errno::EBADF);
        }
        if count < 0 {
            return Ok(errno::EINVAL);
        }
        let addrs = match buffer(bus, start, count) {
            Ok(addrs) => addrs,
            Err(e) => return Ok(e),
        };
        let mut octets = vec![0_u8; addrs.len()];
        let n = loop {
            match self.stdin.read(&mut octets) {
                Err(e) if e.kind() == io::ErrorKind::Interrupted => {}
                result => break result?,
            }
        };
        for (&addr, &octet) in addrs.iter().zip(&octets[..n]) {
            bus.write(
                addr,
                Tryte::new(octet.into()).expect("an octet fits a tryte"),
            )
            .expect("checked above");
        }
        Ok(n as i64)
    }
}

impl<I: Read, O: Write, E: Write> Environment for MinimalEnv<I, O, E> {
    fn ecall(&mut self, regs: &mut Registers, bus: &mut impl Bus) -> io::Result<Control> {
        let result = match regs.get(Reg::A5).value() {
            service::EXIT => {
                let width = tisa::instruction::Width::unsigned(8).expect("8 bits");
                let status = wrap_binary(regs.get(Reg::A0).into(), width);
                self.stdout.flush()?;
                self.stderr.flush()?;
                return Ok(Control::Exit(status as u8));
            }
            service::WRITE => self.write(regs, bus)?,
            service::READ => self.read(regs, bus)?,
            _ => errno::ENOSYS,
        };
        regs.set(
            Reg::A0,
            Word::new(result.into()).expect("a result fits a word"),
        );
        Ok(Control::Continue)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::access::write_all;
    use crate::bus::Ram;

    const BASE: i64 = 19683;

    fn w(v: i64) -> Word {
        Word::new(v.into()).unwrap()
    }

    type TestEnv = MinimalEnv<&'static [u8], Vec<u8>, Vec<u8>>;

    fn call(env: &mut TestEnv, ram: &mut Ram, args: &[(Reg, i64)]) -> (Control, i64) {
        let mut regs = Registers::new();
        for &(r, v) in args {
            regs.set(r, w(v));
        }
        let control = env.ecall(&mut regs, ram).unwrap();
        (control, regs.get(Reg::A0).value())
    }

    fn env(input: &'static [u8]) -> TestEnv {
        MinimalEnv::new(input, Vec::new(), Vec::new())
    }

    #[test]
    fn write_sends_octets() {
        let mut ram = Ram::new(w(BASE), 9);
        write_all(
            &mut ram,
            w(BASE),
            &[72, 105].map(|v| Tryte::new(v).unwrap()),
        )
        .unwrap();
        let mut e = env(b"");
        let args = [(Reg::A5, 2), (Reg::A0, 1), (Reg::A1, BASE), (Reg::A2, 2)];
        assert_eq!(call(&mut e, &mut ram, &args), (Control::Continue, 2));
        assert_eq!(e.into_inner().1, b"Hi");
    }

    #[test]
    fn write_errors() {
        let mut ram = Ram::new(w(BASE), 9);
        ram.write(w(BASE + 1), Tryte::new(256).unwrap()).unwrap();
        let mut e = env(b"");
        let mut result = |fd, addr, count| {
            call(
                &mut e,
                &mut ram,
                &[
                    (Reg::A5, 2),
                    (Reg::A0, fd),
                    (Reg::A1, addr),
                    (Reg::A2, count),
                ],
            )
            .1
        };
        assert_eq!(result(0, BASE, 1), errno::EBADF);
        assert_eq!(result(1, BASE, -1), errno::EINVAL);
        assert_eq!(result(1, BASE + 5, 5), errno::EFAULT);
        assert_eq!(result(1, BASE, 2), errno::EINVAL, "256 is not an octet");
        assert_eq!(result(1, 0, 0), 0, "an empty buffer is always valid");
        assert!(e.into_inner().1.is_empty(), "nothing was written");
    }

    #[test]
    fn read_stores_octets() {
        let mut ram = Ram::new(w(BASE), 9);
        let mut e = env(b"ok");
        let args = [(Reg::A5, 3), (Reg::A0, 0), (Reg::A1, BASE), (Reg::A2, 5)];
        assert_eq!(call(&mut e, &mut ram, &args), (Control::Continue, 2));
        assert_eq!(
            ram.as_slice()[..2],
            [111, 107].map(|v| Tryte::new(v).unwrap())
        );
        assert_eq!(
            call(&mut e, &mut ram, &args),
            (Control::Continue, 0),
            "end of input"
        );
    }

    #[test]
    fn exit_status_and_unknown_service() {
        let mut ram = Ram::new(w(BASE), 9);
        let mut e = env(b"");
        assert_eq!(
            call(&mut e, &mut ram, &[(Reg::A5, 1), (Reg::A0, -1)]).0,
            Control::Exit(255)
        );
        assert_eq!(
            call(&mut e, &mut ram, &[(Reg::A5, 99)]),
            (Control::Continue, errno::ENOSYS)
        );
    }
}
