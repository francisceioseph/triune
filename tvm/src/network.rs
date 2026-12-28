//! The network card of the full platform (spec §9.8, ADR-0116), and what it is
//! joined to: a [`Cable`] that carries frames to other machines.
//!
//! A [`Hub`] joins machines of one process and is as deterministic as they are, so
//! tests can lose, repeat and delay frames and still repeat a run. A
//! [`Folder`] joins machines of one host, each a process of its own, by datagram
//! sockets in a directory. Neither needs the network of the host, nor reaches it.

use std::collections::VecDeque;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use tisa::{Tryte, Word};

use crate::bus::Ram;
use crate::device::Offset;

/// The offset of `STATION`.
pub const STATION: Offset = 0;
/// The offset of `LINK`.
pub const LINK: Offset = 3;
/// The offset of `SEND_ADDRESS`.
pub const SEND_ADDRESS: Offset = 6;
/// The offset of `SEND`.
pub const SEND: Offset = 9;
/// The offset of `RECEIVE_ADDRESS`.
pub const RECEIVE_ADDRESS: Offset = 12;
/// The offset of `RECEIVED`.
pub const RECEIVED: Offset = 15;

/// The octets of the shortest frame: two addresses and a type.
pub const SHORTEST_FRAME: usize = 14;
/// The octets of the longest frame: 1500 after those.
pub const LONGEST_FRAME: usize = 1514;
/// How many frames the card keeps until software takes them; more are lost.
pub const FRAMES: usize = 81;
/// The largest station number, 2²⁴ − 1.
pub const MAX_STATION: u32 = (1 << 24) - 1;

fn tryte(v: i64) -> Tryte {
    Tryte::new(v.into()).expect("an octet fits a tryte")
}

/// What carries the frames of a card to the others. Like a real cable it may
/// lose them, and nobody is told.
pub trait Cable: Send {
    /// Carries `frame` to every other machine.
    fn send(&mut self, frame: &[u8]);
    /// The next frame that came, if one did. Never waits.
    fn receive(&mut self) -> Option<Vec<u8>>;
}

/// The network card: `STATION`, `LINK`, `SEND_ADDRESS`, `SEND`,
/// `RECEIVE_ADDRESS` and `RECEIVED` at offsets 0 to 15 (spec §9.8). It is
/// interrupt source 5.
#[derive(Default)]
pub struct Network {
    cable: Option<Box<dyn Cable>>,
    station: u32,
    from: Word,
    to: Word,
    queue: VecDeque<Vec<u8>>,
}

impl core::fmt::Debug for Hub {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.debug_struct("Hub")
            .field("machines", &self.wires().ports.len())
            .finish_non_exhaustive()
    }
}

impl core::fmt::Debug for Network {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.debug_struct("Network")
            .field("station", &self.station)
            .field("link", &self.cable.is_some())
            .field("frames", &self.queue.len())
            .finish_non_exhaustive()
    }
}

impl Network {
    /// A card with the number `station`, joined to `cable`.
    ///
    /// # Panics
    ///
    /// Panics if `station` is over [`MAX_STATION`].
    #[must_use]
    pub fn new(station: u32, cable: Box<dyn Cable>) -> Self {
        assert!(station <= MAX_STATION, "a station number has 24 bits");
        Self {
            cable: Some(cable),
            station,
            ..Self::default()
        }
    }

    /// Another card in the same state, without a cable.
    #[must_use]
    pub fn copy(&self) -> Self {
        Self {
            cable: None,
            queue: self.queue.clone(),
            ..*self
        }
    }

    /// Whether `offset` is a register.
    #[must_use]
    pub const fn has(offset: Offset) -> bool {
        matches!(
            offset,
            STATION | LINK | SEND_ADDRESS | SEND | RECEIVE_ADDRESS | RECEIVED
        )
    }

    /// Reads a register.
    #[must_use]
    pub fn read(&self, offset: Offset) -> Word {
        let count = |n: usize| Word::from(i32::try_from(n).expect("a frame is short"));
        match offset {
            STATION => Word::new(self.station.into()).expect("24 bits fit"),
            LINK => count(self.cable.is_some().into()),
            SEND_ADDRESS => self.from,
            RECEIVE_ADDRESS => self.to,
            RECEIVED => count(self.queue.front().map_or(0, Vec::len)),
            _ => Word::ZERO,
        }
    }

    /// Writes a register. Returns whether it wrote RAM, which ends the hart's
    /// reservation.
    pub fn write(&mut self, offset: Offset, value: Word, ram: &mut Ram) -> bool {
        match offset {
            SEND_ADDRESS => self.from = value,
            RECEIVE_ADDRESS => self.to = value,
            SEND => self.send(value, ram),
            RECEIVED if value.value() == -1 => {
                self.queue.pop_front();
            }
            RECEIVED if value.value() == 1 => return self.take(ram),
            _ => {}
        }
        false
    }

    /// Whether interrupt source 5 is pending: a frame waits.
    #[must_use]
    pub fn pending(&self) -> bool {
        !self.queue.is_empty()
    }

    /// Takes in the frames that the cable brought.
    pub fn poll(&mut self) {
        let Some(cable) = &mut self.cable else {
            return;
        };
        while let Some(frame) = cable.receive() {
            let fits = (SHORTEST_FRAME..=LONGEST_FRAME).contains(&frame.len());
            if fits && self.queue.len() < FRAMES {
                self.queue.push_back(frame);
            }
        }
    }

    /// Sends `length` octets, if they are octets in RAM and a frame may have as
    /// many.
    fn send(&mut self, length: Word, ram: &mut Ram) {
        let (Some(cable), Some(n)) = (&mut self.cable, usize::try_from(length.value()).ok()) else {
            return;
        };
        if !(SHORTEST_FRAME..=LONGEST_FRAME).contains(&n) {
            return;
        }
        let Some(trytes) = ram.range_mut(self.from, n) else {
            return;
        };
        let frame: Option<Vec<u8>> = trytes
            .iter()
            .map(|t| u8::try_from(t.value()).ok())
            .collect();
        if let Some(frame) = frame {
            cable.send(&frame);
        }
    }

    /// Moves the oldest frame to RAM. It is gone even if there is no RAM.
    fn take(&mut self, ram: &mut Ram) -> bool {
        let Some(frame) = self.queue.pop_front() else {
            return false;
        };
        let Some(trytes) = ram.range_mut(self.to, frame.len()) else {
            return false;
        };
        for (t, octet) in trytes.iter_mut().zip(frame) {
            *t = tryte(octet.into());
        }
        true
    }
}

/// What a [`Hub`] does with a frame.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Fate {
    /// Carries it.
    Arrive,
    /// Loses it.
    Lose,
    /// Carries it twice.
    Twice,
    /// Carries it after the next one.
    Late,
}

/// Decides the fate of frame *n*, counted from 0, from its octets.
type Decide = Box<dyn FnMut(u64, &[u8]) -> Fate + Send>;

#[derive(Default)]
struct Wires {
    ports: Vec<VecDeque<Vec<u8>>>,
    late: Vec<(usize, Vec<u8>)>,
    decide: Option<Decide>,
    count: u64,
}

impl Wires {
    fn carry(&mut self, from: usize, frame: &[u8]) {
        for (i, port) in self.ports.iter_mut().enumerate() {
            if i != from {
                port.push_back(frame.to_vec());
            }
        }
    }
}

/// Joins the machines of one process. What arrives, and when, depends only on what
/// they send and on the order in which they run.
#[derive(Clone, Default)]
pub struct Hub(Arc<Mutex<Wires>>);

impl Hub {
    /// A hub with no machine.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// A hub that asks `decide` what to do with each frame.
    #[must_use]
    pub fn with_trouble(decide: impl FnMut(u64, &[u8]) -> Fate + Send + 'static) -> Self {
        let hub = Self::new();
        hub.wires().decide = Some(Box::new(decide));
        hub
    }

    /// A cable to the hub for one more machine.
    #[must_use]
    pub fn cable(&self) -> Box<dyn Cable> {
        let mut wires = self.wires();
        wires.ports.push(VecDeque::new());
        Box::new(Port {
            hub: self.clone(),
            number: wires.ports.len() - 1,
        })
    }

    /// How many frames were sent so far.
    #[must_use]
    pub fn frames(&self) -> u64 {
        self.wires().count
    }

    fn wires(&self) -> MutexGuard<'_, Wires> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

struct Port {
    hub: Hub,
    number: usize,
}

impl Cable for Port {
    fn send(&mut self, frame: &[u8]) {
        let mut wires = self.hub.wires();
        let n = wires.count;
        wires.count += 1;
        let fate = wires.decide.as_mut().map_or(Fate::Arrive, |d| d(n, frame));
        let late = core::mem::take(&mut wires.late);
        match fate {
            Fate::Arrive => wires.carry(self.number, frame),
            Fate::Lose => {}
            Fate::Twice => {
                wires.carry(self.number, frame);
                wires.carry(self.number, frame);
            }
            Fate::Late => wires.late.push((self.number, frame.to_vec())),
        }
        for (from, frame) in late {
            wires.carry(from, &frame);
        }
    }

    fn receive(&mut self) -> Option<Vec<u8>> {
        self.hub.wires().ports[self.number].pop_front()
    }
}

#[cfg(unix)]
pub use folder::{Claim, Folder};

/// A card joined to the machines that name the same folder.
///
/// # Errors
///
/// Returns the host's error, or [`ErrorKind::Unsupported`](std::io::ErrorKind) where
/// the host has no sockets in folders.
pub fn join_folder(path: &std::path::Path) -> std::io::Result<Network> {
    #[cfg(unix)]
    {
        let (cable, station) = Folder::join(path)?;
        Ok(Network::new(station, Box::new(cable)))
    }
    #[cfg(not(unix))]
    {
        let _ = path;
        Err(std::io::ErrorKind::Unsupported.into())
    }
}

/// Where the host has no sockets in folders, nothing can be claimed.
#[cfg(not(unix))]
#[derive(Debug)]
pub struct Claim;

#[cfg(not(unix))]
impl Claim {
    /// Always fails.
    ///
    /// # Errors
    ///
    /// Returns [`ErrorKind::Unsupported`](std::io::ErrorKind).
    pub fn new(_: &std::path::Path) -> std::io::Result<Self> {
        Err(std::io::ErrorKind::Unsupported.into())
    }
}

#[cfg(unix)]
mod folder {
    use std::io::{self, ErrorKind};
    use std::os::unix::net::UnixDatagram;
    use std::path::{Path, PathBuf};
    use std::time::{Duration, Instant};

    use super::{Cable, LONGEST_FRAME};

    /// The machines that a folder can join.
    pub const MACHINES: u32 = 243;

    /// How long the list of the others is believed.
    const FRESH: Duration = Duration::from_millis(200);

    /// A datagram socket at a path that no other process has at the same time.
    #[derive(Debug)]
    pub struct Claim {
        socket: UnixDatagram,
        path: PathBuf,
    }

    impl Claim {
        /// Makes the socket. One that a process left behind is replaced.
        ///
        /// # Errors
        ///
        /// Returns [`ErrorKind::AddrInUse`] if a process has it, or something else is
        /// at `path`, or the host's error.
        pub fn new(path: &Path) -> io::Result<Self> {
            let bind = || UnixDatagram::bind(path);
            let socket = match bind() {
                Err(e) if e.kind() == ErrorKind::AddrInUse && is_left_behind(path)? => {
                    std::fs::remove_file(path)?;
                    bind()?
                }
                other => other?,
            };
            Ok(Self {
                socket,
                path: path.to_path_buf(),
            })
        }
    }

    impl Drop for Claim {
        fn drop(&mut self) {
            let _ = std::fs::remove_file(&self.path);
        }
    }

    /// Joins machines that are processes of one host: each has a datagram socket
    /// in the folder, whose name is its station number, and sends each frame to
    /// all others. Nothing has to run besides them.
    #[derive(Debug)]
    pub struct Folder {
        claim: Claim,
        place: PathBuf,
        others: Vec<PathBuf>,
        looked: Option<Instant>,
    }

    impl Folder {
        /// Joins the machines in `folder`, which is made if it is not there, with
        /// the first number from 1 on that no other has. Returns the number too.
        ///
        /// # Errors
        ///
        /// Returns the host's error if there can be no folder or socket, or
        /// [`ErrorKind::AddrInUse`] if all numbers are taken.
        pub fn join(folder: &Path) -> io::Result<(Self, u32)> {
            std::fs::create_dir_all(folder)?;
            for n in 1..=MACHINES {
                let claim = match Claim::new(&folder.join(n.to_string())) {
                    Ok(claim) => claim,
                    Err(e) if e.kind() == ErrorKind::AddrInUse => continue,
                    Err(e) => return Err(e),
                };
                claim.socket.set_nonblocking(true)?;
                let it = Self {
                    claim,
                    place: folder.to_path_buf(),
                    others: Vec::new(),
                    looked: None,
                };
                return Ok((it, n));
            }
            Err(ErrorKind::AddrInUse.into())
        }

        /// Reads who else is there.
        fn look(&mut self) {
            self.others.clear();
            for entry in std::fs::read_dir(&self.place).into_iter().flatten() {
                let Ok(entry) = entry else { continue };
                let name = entry.file_name();
                let number = name.to_str().and_then(|n| n.parse::<u32>().ok());
                if number.is_some() && entry.path() != self.claim.path {
                    self.others.push(entry.path());
                }
            }
            self.looked = Some(Instant::now());
        }
    }

    /// Whether `path` is the socket of a machine that ended without removing it.
    /// Anything else in its place is left alone.
    fn is_left_behind(path: &Path) -> io::Result<bool> {
        match UnixDatagram::unbound()?.connect(path) {
            Err(e) if e.kind() == ErrorKind::ConnectionRefused => {
                use std::os::unix::fs::FileTypeExt;
                Ok(std::fs::symlink_metadata(path)?.file_type().is_socket())
            }
            _ => Ok(false),
        }
    }

    impl Cable for Folder {
        fn send(&mut self, frame: &[u8]) {
            if self.looked.is_none_or(|t| t.elapsed() > FRESH) {
                self.look();
            }
            for path in &self.others {
                // One that has ended, or takes in nothing, loses it.
                let _ = self.claim.socket.send_to(frame, path);
            }
        }

        fn receive(&mut self) -> Option<Vec<u8>> {
            let mut frame = [0; LONGEST_FRAME + 1];
            let (n, from) = self.claim.socket.recv_from(&mut frame).ok()?;
            if from
                .as_pathname()
                .is_some_and(|p| !self.others.iter().any(|o| o == p))
            {
                self.looked = None; // it has just come
            }
            Some(frame[..n].to_vec())
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn w(v: i64) -> Word {
        Word::new(v.into()).unwrap()
    }

    fn ram_with(octets: &[u8]) -> Ram {
        let mut ram = Ram::new(w(19_683), 19_683);
        for (t, &o) in ram
            .range_mut(w(19_683), octets.len())
            .unwrap()
            .iter_mut()
            .zip(octets)
        {
            *t = tryte(o.into());
        }
        ram
    }

    #[test]
    fn a_frame_goes_from_ram_to_ram() {
        let hub = Hub::new();
        let mut one = Network::new(1, hub.cable());
        let mut two = Network::new(2, hub.cable());
        let frame: Vec<u8> = (100..160).collect();
        let mut ram = ram_with(&frame);
        one.write(SEND_ADDRESS, w(19_683), &mut ram);
        assert!(!one.write(SEND, w(60), &mut ram));
        one.poll();
        assert!(!one.pending(), "its own frame does not come back");
        assert!(!two.pending());
        two.poll();
        assert!(two.pending());
        assert_eq!(two.read(RECEIVED), w(60));
        two.write(RECEIVE_ADDRESS, w(20_000), &mut ram);
        assert!(two.write(RECEIVED, w(1), &mut ram));
        assert_eq!(two.read(RECEIVED), w(0));
        let got = ram.range_mut(w(20_000), 60).unwrap().to_vec();
        assert_eq!(
            got,
            frame.iter().map(|&o| tryte(o.into())).collect::<Vec<_>>()
        );
        assert_eq!((one.read(STATION), one.read(LINK)), (w(1), w(1)));
        assert_eq!(Network::default().read(LINK), w(0));
    }

    #[test]
    fn what_is_no_frame_is_not_sent() {
        let hub = Hub::new();
        let mut one = Network::new(1, hub.cable());
        let mut two = Network::new(2, hub.cable());
        let mut ram = ram_with(&[1; 2000]);
        one.write(SEND_ADDRESS, w(19_683), &mut ram);
        for n in [0, -1, 13, 1515] {
            one.write(SEND, w(n), &mut ram);
        }
        one.write(SEND_ADDRESS, w(39_300), &mut ram); // past the end of RAM
        one.write(SEND, w(1000), &mut ram);
        *ram.range_mut(w(19_690), 1).unwrap().first_mut().unwrap() = tryte(-1);
        one.write(SEND_ADDRESS, w(19_683), &mut ram);
        one.write(SEND, w(60), &mut ram); // not all are octets
        two.poll();
        assert!(!two.pending());
        // Taken where there is no RAM, a frame is lost and RAM stays as it is.
        one.write(SEND_ADDRESS, w(20_000), &mut ram);
        one.write(SEND, w(14), &mut ram);
        two.poll();
        assert!(!two.write(RECEIVED, w(1), &mut ram));
        assert!(!two.pending());
    }

    #[test]
    fn a_full_card_loses_frames_and_a_hub_can_make_trouble() {
        let hub = Hub::with_trouble(|n, _| match n {
            0 => Fate::Lose,
            1 => Fate::Late,
            2 => Fate::Twice,
            _ => Fate::Arrive,
        });
        let mut cable = hub.cable();
        let mut card = Network::new(2, hub.cable());
        for i in 0..4 {
            cable.send(&[i; 14]);
        }
        card.poll();
        let first: Vec<u8> = card.queue.iter().map(|f| f[0]).collect();
        assert_eq!(first, [2, 2, 1, 3]);
        for _ in 0..200 {
            cable.send(&[9; 14]);
        }
        card.poll();
        assert_eq!(card.queue.len(), FRAMES);
    }

    #[cfg(unix)]
    #[test]
    fn a_folder_joins_processes() {
        let dir = std::env::temp_dir().join(format!("triune-cable-{}", std::process::id()));
        let (mut one, n) = Folder::join(&dir).unwrap();
        assert_eq!(n, 1);
        let (mut two, n) = Folder::join(&dir).unwrap();
        assert_eq!(n, 2);
        one.send(&[7; 20]);
        assert_eq!(two.receive(), Some(vec![7; 20]));
        assert_eq!((one.receive(), two.receive()), (None, None));
        // One that comes later is found, and one that ended is no trouble.
        let (mut three, n) = Folder::join(&dir).unwrap();
        assert_eq!(n, 3);
        three.send(&[8; 20]);
        assert_eq!(one.receive(), Some(vec![8; 20]));
        one.send(&[9; 20]);
        assert_eq!(three.receive(), Some(vec![9; 20]));
        drop(two);
        one.send(&[9; 20]);
        // A socket left behind is used again, and a file is not touched.
        drop(three);
        drop(std::os::unix::net::UnixDatagram::bind(dir.join("2")).unwrap());
        std::fs::write(dir.join("3"), "mine").unwrap();
        let (two, n) = Folder::join(&dir).unwrap();
        assert_eq!(n, 2);
        let (four, n) = Folder::join(&dir).unwrap();
        assert_eq!(n, 4);
        assert_eq!(std::fs::read(dir.join("3")).unwrap(), b"mine");
        drop((one, two, four));
        std::fs::remove_file(dir.join("3")).unwrap();
        std::fs::remove_dir(&dir).unwrap();
    }
}
