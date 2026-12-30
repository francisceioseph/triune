//! The mkfs of Triune OS's file system (ADR-0029, ADR-0084, ADR-0085): builds
//! a disk image from directories, files, links and devices, and checks one.
//!
//! | Blocks | Contents |
//! |--------|----------|
//! | 0 | unused |
//! | 1 | the superblock: `magic`, `size`, `ninodes`, `inodestart`, `bmapstart`, `datastart`, `logstart` |
//! | `logstart` … | the journal: its header, then 54 blocks |
//! | `inodestart` … | inodes, 29 to a block, 25 words each |
//! | `bmapstart` … | the map of blocks, one tryte each: 0 free, 1 used |
//! | `datastart` … | data: directories, files and links |
//!
//! ADR-0085 has the fields of an inode and the records of a directory. A file
//! holds one octet in each tryte. The image is written as tryte pairs
//! (spec §9.8).

use std::collections::{BTreeMap, BTreeSet};

/// Trytes in a block: one page.
pub const BLOCK: usize = 2187;
/// The superblock's `magic`: the trytes 84, 70, 53, `TF5` in ASCII, the
/// format of ADR-0085.
pub const MAGIC: i64 = 20_534_663_811;
/// What an executable begins with, `TXE` (spec §12.6).
const PROGRAM: [u8; 6] = [84, 0, 88, 0, 69, 0];
/// Blocks of the journal, without its header.
pub const LOG_BLOCKS: usize = 54;
/// Blocks of the map at most: one call of the kernel may change them all.
pub const MAP_BLOCKS: usize = 9;
/// The root directory's inode.
pub const ROOT: usize = 1;
/// Inodes in a block.
pub const IPB: usize = 29;
/// Trytes in an inode: 25 words.
pub const INODE_TRYTES: usize = 75;
/// The word of an inode where its block numbers begin.
const ADDRS: usize = 11;
/// Trytes of a directory's record before the name.
pub const RECORD: usize = 6;
/// Octets of a name.
pub const DIRSIZ: usize = 255;
/// Octets of a symbolic link's target.
pub const TARGET_OCTETS: usize = 1023;
/// Direct blocks of an inode.
pub const NDIRECT: usize = 12;
/// Block numbers in an indirect block.
pub const NINDIRECT: usize = 729;

/// The type of an inode.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    /// A directory.
    Dir = 1,
    /// A file.
    File = 2,
    /// A device.
    Device = 3,
    /// A symbolic link.
    Link = 4,
}

#[derive(Clone, Debug)]
struct Inode {
    kind: Kind,
    major: i64,
    minor: i64,
    nlink: i64,
    mode: i64,
    uid: i64,
    gid: i64,
    data: Vec<i16>,
    entries: BTreeMap<String, usize>,
    order: Vec<String>,
}

/// A file system being built.
#[derive(Clone, Debug)]
pub struct Fs {
    size: usize,
    ninodes: usize,
    inodes: Vec<Option<Inode>>,
    time: i64,
}

/// Why a file system could not be built.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum FsError {
    /// A name is longer than 255 octets, or empty; or a target is too long.
    Name(String),
    /// A path names something that exists, or goes through a file.
    Path(String),
    /// There are not enough inodes or blocks.
    Full,
}

impl core::fmt::Display for FsError {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        match self {
            Self::Name(n) => write!(f, "invalid name {n:?}"),
            Self::Path(p) => write!(f, "invalid path {p:?}"),
            Self::Full => f.write_str("the file system is full"),
        }
    }
}

impl std::error::Error for FsError {}

/// The three balanced trytes of a word, least significant first.
fn word_trytes(v: i64) -> [i16; 3] {
    let mut v = v;
    core::array::from_fn(|_| {
        let t = (v + 9841).rem_euclid(19_683) - 9841;
        v = (v - t) / 19_683;
        t as i16
    })
}

fn put_word(trytes: &mut [i16], at: usize, v: i64) {
    trytes[at..at + 3].copy_from_slice(&word_trytes(v));
}

/// Writes a block of block numbers at `next`, which moves on. Returns its
/// number.
fn put_numbers(trytes: &mut [i16], next: &mut usize, numbers: &[i64]) -> Result<i64, FsError> {
    let block = *next;
    if (block + 1) * BLOCK > trytes.len() {
        return Err(FsError::Full);
    }
    for (i, n) in numbers.iter().enumerate() {
        put_word(trytes, block * BLOCK + 3 * i, *n);
    }
    *next += 1;
    Ok(block as i64)
}

/// The blocks of a directory: records that fill each block (ADR-0085).
fn records(dir: &Inode) -> Vec<i16> {
    let mut data: Vec<i16> = Vec::new();
    let mut last = 0;
    // The last record of a block takes what is left of it.
    let close = |data: &mut Vec<i16>, last: usize| {
        data.resize(data.len().div_ceil(BLOCK) * BLOCK, 0);
        data[last + 3] = (data.len() - last) as i16;
    };
    for name in &dir.order {
        let len = (RECORD + name.len()).div_ceil(3) * 3;
        if data.len() % BLOCK + len > BLOCK {
            close(&mut data, last);
        }
        last = data.len();
        data.extend(word_trytes(dir.entries[name] as i64));
        data.extend([len as i16, name.len() as i16, 0]);
        data.extend(name.bytes().map(i16::from));
        data.resize(last + len, 0);
        if data.len() % BLOCK == 0 {
            last = data.len() - len;
        }
    }
    close(&mut data, last);
    data
}

/// The records in use of a directory's `data`: the inode and the name of each;
/// and whether the records are right.
fn names(data: &[i16]) -> (Vec<(usize, Vec<i16>)>, bool) {
    let mut found = Vec::new();
    for block in data.chunks(BLOCK) {
        let mut at = 0;
        while at < BLOCK {
            let Some(head) = block.get(at..at + RECORD) else {
                return (found, false);
            };
            let len = usize::try_from(head[3]).unwrap_or(0);
            let n = usize::try_from(head[4]).unwrap_or(BLOCK);
            if len < RECORD || len % 3 != 0 || at + len > block.len() || RECORD + n > len {
                return (found, false);
            }
            let inum = head[..3]
                .iter()
                .rev()
                .fold(0, |acc, &t| acc * 19_683 + i64::from(t));
            if inum != 0 {
                let name = block[at + RECORD..][..n].to_vec();
                if name.is_empty() || name.contains(&0) || name.contains(&47) {
                    return (found, false);
                }
                found.push((usize::try_from(inum).unwrap_or(usize::MAX), name));
            }
            at += len;
        }
    }
    (found, data.len() % BLOCK == 0)
}

impl Fs {
    /// An empty file system of `size` blocks and `ninodes` inodes, with a
    /// root directory.
    #[must_use]
    pub fn new(size: usize, ninodes: usize) -> Self {
        let mut fs = Self {
            size,
            ninodes,
            inodes: vec![None; ninodes],
            time: 0,
        };
        fs.inodes[ROOT] = Some(Inode {
            kind: Kind::Dir,
            major: 0,
            minor: 0,
            nlink: 2,
            mode: 0o755,
            uid: 0,
            gid: 0,
            data: Vec::new(),
            entries: BTreeMap::new(),
            order: Vec::new(),
        });
        fs.link(ROOT, ".", ROOT);
        fs.link(ROOT, "..", ROOT);
        fs
    }

    /// Sets the time of every file, in seconds since 1970: 0 unless set,
    /// so that images repeat exactly.
    pub const fn set_time(&mut self, seconds: i64) {
        self.time = seconds;
    }

    fn inode(&mut self, inum: usize) -> &mut Inode {
        self.inodes[inum].as_mut().expect("a used inode")
    }

    fn link(&mut self, dir: usize, name: &str, inum: usize) {
        let d = self.inode(dir);
        d.entries.insert(name.to_owned(), inum);
        d.order.push(name.to_owned());
    }

    fn alloc(&mut self, kind: Kind) -> Result<usize, FsError> {
        let inum = (1..self.ninodes)
            .find(|&i| self.inodes[i].is_none())
            .ok_or(FsError::Full)?;
        self.inodes[inum] = Some(Inode {
            kind,
            major: 0,
            minor: 0,
            nlink: 1,
            mode: match kind {
                Kind::Dir => 0o755,
                Kind::File => 0o644,
                Kind::Device => 0o666,
                Kind::Link => 0o777,
            },
            uid: 0,
            gid: 0,
            data: Vec::new(),
            entries: BTreeMap::new(),
            order: Vec::new(),
        });
        Ok(inum)
    }

    /// The directory that holds the last element of `path`, created with its
    /// parents, and that element.
    fn parent<'p>(&mut self, path: &'p str) -> Result<(usize, &'p str), FsError> {
        let parts: Vec<&str> = path.split('/').filter(|p| !p.is_empty()).collect();
        let Some((last, dirs)) = parts.split_last() else {
            return Err(FsError::Path(path.to_owned()));
        };
        let mut dir = ROOT;
        for d in dirs {
            dir = self.subdir(dir, d)?;
        }
        if last.len() > DIRSIZ || last.contains('\0') {
            return Err(FsError::Name((*last).to_owned()));
        }
        Ok((dir, last))
    }

    /// The directory `name` in `dir`, created if missing.
    fn subdir(&mut self, dir: usize, name: &str) -> Result<usize, FsError> {
        if let Some(&inum) = self.inode(dir).entries.get(name) {
            return match self.inode(inum).kind {
                Kind::Dir => Ok(inum),
                _ => Err(FsError::Path(name.to_owned())),
            };
        }
        if name.len() > DIRSIZ {
            return Err(FsError::Name(name.to_owned()));
        }
        let inum = self.alloc(Kind::Dir)?;
        self.inode(inum).nlink = 2;
        self.link(inum, ".", inum);
        self.link(inum, "..", dir);
        self.link(dir, name, inum);
        self.inode(dir).nlink += 1;
        Ok(inum)
    }

    /// The number of the inode that `path` names, if there is one.
    #[must_use]
    pub fn number_of(&self, path: &str) -> Option<usize> {
        let mut names = path.split('/').filter(|p| !p.is_empty());
        names.try_fold(ROOT, |dir, name| {
            self.inodes[dir].as_ref()?.entries.get(name).copied()
        })
    }

    /// Makes the directory `path` and its parents.
    ///
    /// # Errors
    ///
    /// Returns an error if a name is too long or a file is in the way.
    pub fn mkdir(&mut self, path: &str) -> Result<usize, FsError> {
        let (dir, name) = self.parent(path)?;
        self.subdir(dir, name)
    }

    /// Adds a file holding `octets`, one per tryte. Its mode is 0755 if it is
    /// a program or a script that begins with `#!`, else 0644.
    ///
    /// # Errors
    ///
    /// Returns an error if the path exists or the inodes run out.
    pub fn add_file(&mut self, path: &str, octets: &[u8]) -> Result<usize, FsError> {
        let (dir, name) = self.parent(path)?;
        if self.inode(dir).entries.contains_key(name) {
            return Err(FsError::Path(path.to_owned()));
        }
        let inum = self.alloc(Kind::File)?;
        let file = self.inode(inum);
        file.data = octets.iter().map(|&o| i16::from(o)).collect();
        if octets.starts_with(b"#!") || octets.starts_with(&PROGRAM) {
            file.mode = 0o755;
        }
        self.link(dir, name, inum);
        Ok(inum)
    }

    /// Gives the file `target` a second name, `path`: a hard link.
    ///
    /// # Errors
    ///
    /// Returns an error if `path` exists, or `target` is missing or a
    /// directory.
    pub fn add_link(&mut self, path: &str, target: &str) -> Result<usize, FsError> {
        let (tdir, tname) = self.parent(target)?;
        let inum = *self
            .inode(tdir)
            .entries
            .get(tname)
            .ok_or_else(|| FsError::Path(target.to_owned()))?;
        if self.inode(inum).kind == Kind::Dir {
            return Err(FsError::Path(target.to_owned()));
        }
        let (dir, name) = self.parent(path)?;
        if self.inode(dir).entries.contains_key(name) {
            return Err(FsError::Path(path.to_owned()));
        }
        self.link(dir, name, inum);
        self.inode(inum).nlink += 1;
        Ok(inum)
    }

    /// Adds the symbolic link `path`, which points to `target`.
    ///
    /// # Errors
    ///
    /// Returns an error if the path exists, the inodes run out, or the target
    /// is empty or too long.
    pub fn add_symlink(&mut self, path: &str, target: &str) -> Result<usize, FsError> {
        if target.is_empty() || target.len() > TARGET_OCTETS {
            return Err(FsError::Name(target.to_owned()));
        }
        let (dir, name) = self.parent(path)?;
        if self.inode(dir).entries.contains_key(name) {
            return Err(FsError::Path(path.to_owned()));
        }
        let inum = self.alloc(Kind::Link)?;
        self.inode(inum).data = target.bytes().map(i16::from).collect();
        self.link(dir, name, inum);
        Ok(inum)
    }

    /// Sets the permission bits of a file that one of the other functions
    /// returned.
    pub fn set_mode(&mut self, inum: usize, mode: i64) {
        self.inode(inum).mode = mode;
    }

    /// Gives a file that one of the other functions returned to a user and a
    /// group; without this it is of user 0 and group 0.
    pub fn set_owner(&mut self, inum: usize, uid: i64, gid: i64) {
        let file = self.inode(inum);
        file.uid = uid;
        file.gid = gid;
    }

    /// Adds a device file with the given major number.
    ///
    /// # Errors
    ///
    /// Returns an error if the path exists or the inodes run out.
    pub fn add_device(&mut self, path: &str, major: i64) -> Result<usize, FsError> {
        self.add_device_at(path, major, 0)
    }

    /// As [`Self::add_device`], with the minor number, which tells the devices
    /// of one kind apart.
    ///
    /// # Errors
    ///
    /// As [`Self::add_device`].
    pub fn add_device_at(&mut self, path: &str, major: i64, minor: i64) -> Result<usize, FsError> {
        let (dir, name) = self.parent(path)?;
        if self.inode(dir).entries.contains_key(name) {
            return Err(FsError::Path(path.to_owned()));
        }
        let inum = self.alloc(Kind::Device)?;
        self.inode(inum).major = major;
        self.inode(inum).minor = minor;
        self.link(dir, name, inum);
        Ok(inum)
    }

    /// Writes the image: every block as 2187 tryte pairs.
    ///
    /// # Errors
    ///
    /// Returns [`FsError::Full`] if the data does not fit, or the disk is too
    /// large for the journal.
    pub fn image(&self) -> Result<Vec<u8>, FsError> {
        let inode_blocks = self.ninodes.div_ceil(IPB);
        let bmap_blocks = self.size.div_ceil(BLOCK);
        let logstart = 2;
        let inodestart = logstart + 1 + LOG_BLOCKS;
        let bmapstart = inodestart + inode_blocks;
        let datastart = bmapstart + bmap_blocks;
        if bmap_blocks > MAP_BLOCKS || datastart > self.size {
            return Err(FsError::Full);
        }
        let mut trytes = vec![0_i16; self.size * BLOCK];
        let mut next = datastart;

        for (inum, inode) in self.inodes.iter().enumerate() {
            let Some(inode) = inode else { continue };
            let mut data = inode.data.clone();
            if inode.kind == Kind::Dir {
                data = records(inode);
            }
            let mut addrs = [0_i64; NDIRECT + 2];
            let mut indirect = Vec::new();
            for (b, chunk) in data.chunks(BLOCK).enumerate() {
                if next >= self.size {
                    return Err(FsError::Full);
                }
                let at = next * BLOCK;
                trytes[at..at + chunk.len()].copy_from_slice(chunk);
                if b < NDIRECT {
                    addrs[b] = next as i64;
                } else {
                    indirect.push(next as i64);
                }
                next += 1;
            }
            // Blocks of numbers: the indirect one, then those of the double
            // indirect block, and it.
            let mut middle = Vec::new();
            for (n, numbers) in indirect.chunks(NINDIRECT).enumerate() {
                let block = put_numbers(&mut trytes, &mut next, numbers)?;
                if n == 0 {
                    addrs[NDIRECT] = block;
                } else {
                    middle.push(block);
                }
            }
            if !middle.is_empty() {
                addrs[NDIRECT + 1] = put_numbers(&mut trytes, &mut next, &middle)?;
            }
            let at = (inodestart + inum / IPB) * BLOCK + (inum % IPB) * INODE_TRYTES;
            let fields = [
                inode.kind as i64,
                inode.major,
                inode.minor,
                inode.nlink,
                data.len() as i64,
                inode.mode,
                inode.uid,
                inode.gid,
                self.time,
                self.time,
                self.time,
            ];
            for (i, v) in fields.iter().chain(&addrs).enumerate() {
                put_word(&mut trytes, at + 3 * i, *v);
            }
        }

        for b in 0..next {
            trytes[bmapstart * BLOCK + b] = 1;
        }
        let superblock = [
            MAGIC,
            self.size as i64,
            self.ninodes as i64,
            inodestart as i64,
            bmapstart as i64,
            datastart as i64,
            logstart as i64,
        ];
        for (i, v) in superblock.iter().enumerate() {
            put_word(&mut trytes, BLOCK + 3 * i, *v);
        }
        Ok(trytes.iter().flat_map(|t| t.to_le_bytes()).collect())
    }
}

fn tryte_at(image: &[u8], at: usize) -> i16 {
    i16::from_le_bytes([image[2 * at], image[2 * at + 1]])
}

fn word_at(image: &[u8], at: usize) -> i64 {
    (0..3).rev().fold(0, |acc, i| {
        acc * 19_683 + i64::from(tryte_at(image, at + i))
    })
}

/// The octets of an image that [`holds_this_format`] needs: those of the
/// superblock's `magic`.
pub const MAGIC_END: usize = 2 * (BLOCK + 3);

/// Whether `image`, or its first [`MAGIC_END`] octets, holds a file system
/// of this format: its superblock's `magic` is [`MAGIC`]. A disk of an
/// older format, or no disk image at all, does not.
#[must_use]
pub fn holds_this_format(image: &[u8]) -> bool {
    image.len() >= MAGIC_END && word_at(image, BLOCK) == MAGIC
}

/// The octets of an image that [`blocks_of`] needs.
pub const SIZE_END: usize = MAGIC_END + 6;

/// The blocks of the file system in `image`, of this format, or in its first
/// [`SIZE_END`] octets.
#[must_use]
pub fn blocks_of(image: &[u8]) -> Option<usize> {
    if image.len() < SIZE_END || !holds_this_format(image) {
        return None;
    }
    usize::try_from(word_at(image, BLOCK + 3)).ok()
}

/// How [`check`] ends its words on an inode that no entry names, as a file
/// that is open when its last name goes. The kernel frees it when it starts.
pub const NO_NAME: &str = "has no name";

/// What the journal of `image` holds that its machine must still put in
/// place, if it holds anything: the blocks' numbers, in the order of the log
/// (ADR-0084).
fn journal(image: &[u8]) -> Option<(usize, Vec<usize>)> {
    let size = blocks_of(image).filter(|s| s * 2 * BLOCK <= image.len())?;
    let start = usize::try_from(word_at(image, BLOCK + 18)).ok()?;
    if start == 0 || start + LOG_BLOCKS >= size {
        return None;
    }
    let word = |n: usize| word_at(image, start * BLOCK + 3 * n);
    let count = usize::try_from(word(0))
        .ok()
        .filter(|n| (1..=LOG_BLOCKS).contains(n))?;
    let check = (2..3 + count).fold(word(0), |sum, n| {
        // A word keeps the remainder by 3^27 nearest to 0.
        const WORDS: i128 = 7_625_597_484_987;
        let v = i128::from(sum) * 1_000_001 + i128::from(word(n));
        let half = WORDS / 2;
        i64::try_from((v + half).rem_euclid(WORDS) - half).expect("a word")
    });
    if check != word(1) {
        return None;
    }
    let blocks: Option<Vec<usize>> = (0..count)
        .map(|n| {
            usize::try_from(word(3 + n))
                .ok()
                .filter(|b| (1..size).contains(b))
        })
        .collect();
    Some((start, blocks?))
}

/// Does to `image` what the kernel does when it starts, before it frees the
/// inodes without a name: puts what the journal holds in place, and empties
/// it. Returns the number of blocks.
pub fn recover(image: &mut [u8]) -> usize {
    let Some((start, blocks)) = journal(image) else {
        return 0;
    };
    let octets = 2 * BLOCK;
    for (n, block) in blocks.iter().enumerate() {
        let from = (start + 1 + n) * octets;
        image.copy_within(from..from + octets, block * octets);
    }
    image[start * octets..][..octets].fill(0);
    blocks.len()
}

/// The inodes in use of an image: the type, major, minor, `nlink` and size of
/// each, and the block of each part of it, `None` for a hole.
type Inodes = BTreeMap<usize, ([i64; 5], Vec<Option<usize>>)>;

/// The trytes of the inode `inum` of `image`, zeros in its holes.
fn data_of(image: &[u8], inodes: &Inodes, inum: usize) -> Option<Vec<i16>> {
    let (words, blocks) = inodes.get(&inum)?;
    let trytes = (0..usize::try_from(words[4]).ok()?).map(|i| {
        let block = blocks.get(i / BLOCK).copied().flatten();
        block.map_or(0, |b| tryte_at(image, b * BLOCK + i % BLOCK))
    });
    Some(trytes.collect())
}

/// Reads the inodes of `image`, whose superblock fits, and adds to `wrong` what
/// is wrong with their blocks and with the map.
fn check_blocks(image: &[u8], wrong: &mut Vec<String>) -> Inodes {
    let field = |n: usize| usize::try_from(word_at(image, BLOCK + 3 * n)).unwrap_or(0);
    let (size, ninodes) = (field(1), field(2));
    let (inodestart, bmapstart, datastart) = (field(3), field(4), field(5));
    let mut owner = vec![0_usize; size];
    let mut inodes = Inodes::new();
    for inum in 1..ninodes {
        let at = (inodestart + inum / IPB) * BLOCK + (inum % IPB) * INODE_TRYTES;
        let words: [i64; 5] = core::array::from_fn(|i| word_at(image, at + 3 * i));
        if words[0] == 0 {
            continue;
        }
        if !(1..=6).contains(&words[0]) {
            wrong.push(format!("inode {inum} has type {}", words[0]));
            continue;
        }
        let mut own = |block: i64| -> Option<usize> {
            let b = usize::try_from(block).ok().filter(|b| *b != 0)?;
            if b < datastart || b >= size {
                wrong.push(format!("inode {inum} has block {b}, outside the data"));
                return None;
            }
            if owner[b] != 0 {
                wrong.push(format!("block {b} is of inodes {} and {inum}", owner[b]));
            }
            owner[b] = inum;
            Some(b)
        };
        let mut blocks: Vec<Option<usize>> = (0..NDIRECT)
            .map(|i| own(word_at(image, at + 3 * (ADDRS + i))))
            .collect();
        let numbers = |b: usize| (0..NINDIRECT).map(move |i| word_at(image, b * BLOCK + 3 * i));
        let once = own(word_at(image, at + 3 * (ADDRS + NDIRECT)));
        let twice = own(word_at(image, at + 3 * (ADDRS + NDIRECT + 1)));
        match once {
            Some(b) => blocks.extend(numbers(b).map(&mut own)),
            None if twice.is_some() => blocks.extend([None; NINDIRECT]),
            None => {}
        }
        for middle in twice.into_iter().flat_map(numbers) {
            match own(middle) {
                Some(b) => blocks.extend(numbers(b).map(&mut own)),
                None => blocks.extend([None; NINDIRECT]),
            }
        }
        let last = blocks
            .iter()
            .rposition(Option::is_some)
            .map_or(0, |i| i + 1);
        let trytes = usize::try_from(words[4]).unwrap_or(0);
        let most = NDIRECT + NINDIRECT + NINDIRECT * NINDIRECT;
        if last > trytes.div_ceil(BLOCK) || trytes > most * BLOCK {
            wrong.push(format!(
                "inode {inum} of size {} has {last} blocks",
                words[4]
            ));
        }
        let [mode, uid, gid] = core::array::from_fn(|i| word_at(image, at + 3 * (5 + i)));
        let id = 0..=0xFFFF_FFFE;
        if !(0..=0o7777).contains(&mode) || !id.contains(&uid) || !id.contains(&gid) {
            wrong.push(format!(
                "inode {inum} has mode {mode}, user {uid}, group {gid}"
            ));
        }
        inodes.insert(inum, (words, blocks));
    }
    for (b, &inum) in owner.iter().enumerate() {
        let marked = tryte_at(image, bmapstart * BLOCK + b);
        let used = b < datastart || inum != 0;
        if marked != i16::from(used) {
            wrong.push(format!(
                "block {b} is marked {marked}, and its inode is {inum}"
            ));
        }
    }
    inodes
}

/// What the file or directory `path` of `image` holds, one octet for each
/// tryte; or `None` if it is not there. The image must be a right one.
#[must_use]
pub fn read(image: &[u8], path: &str) -> Option<Vec<u8>> {
    let inodes = check_blocks(image, &mut Vec::new());
    let mut inum = ROOT;
    for name in path.split('/').filter(|n| !n.is_empty()) {
        if inodes.get(&inum)?.0[0] != Kind::Dir as i64 {
            return None;
        }
        let (entries, _) = names(&data_of(image, &inodes, inum)?);
        let name: Vec<i16> = name.bytes().map(i16::from).collect();
        inum = entries.into_iter().find(|(_, n)| *n == name)?.0;
    }
    let trytes = data_of(image, &inodes, inum)?;
    trytes.into_iter().map(|t| u8::try_from(t).ok()).collect()
}

/// What is wrong with the file system in `image`, in words; empty if every
/// rule of ADR-0029 holds:
///
/// - each block belongs to one file at most, and the map says which are used;
/// - the journal is empty (ADR-0084): [`recover`] empties it;
/// - each inode in use is reached from the root, and its `nlink` is how many
///   entries name it;
/// - each directory is made of records that fill its blocks, starts with `.`
///   and `..`, and has no name twice.
#[must_use]
pub fn check(image: &[u8]) -> Vec<String> {
    let mut wrong = Vec::new();
    if journal(image).is_some() {
        wrong.push("the journal holds changes that are not in place".to_owned());
    }
    let Some(size) = blocks_of(image).filter(|s| s * 2 * BLOCK <= image.len()) else {
        return vec!["no file system of this format".to_owned()];
    };
    let field = |n: usize| usize::try_from(word_at(image, BLOCK + 3 * n)).unwrap_or(0);
    let (ninodes, inodestart, bmapstart, datastart) = (field(2), field(3), field(4), field(5));
    if datastart > size || bmapstart > datastart || inodestart + ninodes.div_ceil(IPB) > bmapstart {
        return vec!["a superblock that does not fit".to_owned()];
    }

    let inodes = check_blocks(image, &mut wrong);

    // The entries, from the root on: (directory, the one above it).
    let mut links: BTreeMap<usize, i64> = BTreeMap::new();
    let mut to_read = vec![(ROOT, ROOT)];
    while let Some((dir, above)) = to_read.pop() {
        if inodes.get(&dir).is_none_or(|(w, _)| w[0] != 1) {
            wrong.push(format!("directory {dir} is not one"));
            continue;
        }
        let data = data_of(image, &inodes, dir).unwrap_or_default();
        let (entries, right) = names(&data);
        if !right || entries.len() < 2 {
            wrong.push(format!("directory {dir} has records that are not right"));
        }
        let mut seen = BTreeSet::new();
        for (n, (inum, name)) in entries.into_iter().enumerate() {
            let name: String = name
                .into_iter()
                .map(|t| u8::try_from(t).map_or('\u{fffd}', char::from))
                .collect();
            let expected = [(".", dir), ("..", above)].get(n).copied();
            if expected.is_some_and(|e| e != (name.as_str(), inum)) {
                wrong.push(format!("entry {n} of directory {dir} is {name:?}, {inum}"));
            }
            *links.entry(inum).or_default() += 1;
            if !seen.insert(name.clone()) {
                wrong.push(format!("directory {dir} has {name:?} twice"));
            }
            match inodes.get(&inum) {
                None => wrong.push(format!(
                    "{name:?} of directory {dir} names free inode {inum}"
                )),
                Some((w, _)) if w[0] == 1 && n >= 2 => {
                    if links[&inum] > 1 {
                        wrong.push(format!("directory {inum} has two names"));
                    } else {
                        to_read.push((inum, dir));
                    }
                }
                Some(_) => {}
            }
        }
    }
    for (inum, (words, _)) in &inodes {
        let found = links.get(inum).copied().unwrap_or(0);
        if found != words[3] {
            wrong.push(format!(
                "inode {inum} has {} links and {found} names",
                words[3]
            ));
        } else if found == 0 {
            wrong.push(format!("inode {inum} {NO_NAME}"));
        }
    }
    wrong
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The checker finds what a careless kernel could leave.
    #[test]
    fn the_checker_finds_what_is_wrong() {
        let mut fs = Fs::new(100, 80);
        fs.add_file("/d/a", &vec![b'x'; 13 * BLOCK]).unwrap();
        fs.add_file("/d/b", b"b").unwrap();
        fs.add_link("/c", "/d/b").unwrap();
        fs.add_device("/null", 4).unwrap();
        let good = fs.image().unwrap();
        assert_eq!(check(&good), [""; 0]);

        // Inodes: 1 the root, 2 /d, 3 /d/a, 4 /d/b, 5 /null.
        let inode = |inum: usize, word: usize| 57 * BLOCK + inum * INODE_TRYTES + 3 * word;
        let with = |at: usize, v: i64| {
            let mut image = good.clone();
            for (i, t) in word_trytes(v).iter().enumerate() {
                image[2 * (at + i)..][..2].copy_from_slice(&t.to_le_bytes());
            }
            check(&image)
        };
        let told = |wrong: Vec<String>, what: &str| {
            assert!(wrong.iter().any(|w| w.contains(what)), "{what}: {wrong:?}");
        };
        told(check(&good[..2 * BLOCK]), "no file system");
        told(with(inode(4, 3), 1), "inode 4 has 1 links and 2 names");
        told(with(inode(4, 0), 0), "names free inode 4");
        told(with(inode(4, 0), 9), "inode 4 has type 9");
        told(with(inode(4, 11), 99), "block 99 is marked 0");
        told(with(inode(4, 11), 3), "outside the data");
        told(with(inode(4, 4), 0), "inode 4 of size 0 has 1 blocks");
        let of_a = word_at(&good, inode(3, 11));
        told(with(inode(4, 11), of_a), "is of inodes 3 and 4");
        let of_d = usize::try_from(word_at(&good, inode(2, 11))).unwrap() * BLOCK;
        told(with(of_d, 4), "entry 0 of directory 2");
        told(with(of_d + 18, 0), "inode 3 has 1 links and 0 names");
        // A record of 8 trytes, where the first has 9 and a name of 1.
        told(
            with(of_d + 3, 8 + 19_683),
            "directory 2 has records that are not right",
        );
    }

    #[test]
    fn only_this_format_is_recognized() {
        let image = Fs::new(100, 80).image().unwrap();
        assert!(holds_this_format(&image));
        assert_eq!(blocks_of(&image[..SIZE_END]), Some(100));
        assert_eq!(blocks_of(&image[..SIZE_END - 1]), None);
        assert!(!holds_this_format(&image[..2 * BLOCK]));
        let mut old = image.clone();
        old[2 * BLOCK + 4] = 52; // `TF4`: the format before ADR-0085
        assert!(!holds_this_format(&old));
    }

    #[test]
    fn the_magic_spells_tf5() {
        assert_eq!(word_trytes(MAGIC), [84, 70, 53]);
    }

    #[test]
    fn an_image_has_a_superblock_root_and_files() {
        let mut fs = Fs::new(100, 80);
        fs.set_time(1_765_324_800);
        fs.add_file("/etc/motd", b"hi\n").unwrap();
        fs.add_device("/dev/console", 1).unwrap();
        let image = fs.image().unwrap();
        assert_eq!(image.len(), 100 * BLOCK * 2);
        assert_eq!(word_at(&image, BLOCK), MAGIC);
        // The journal is at 2 … 56 and 80 inodes take 3 blocks: the map is
        // block 60, data starts at 61.
        assert_eq!(word_at(&image, BLOCK + 18), 2);
        assert_eq!(word_at(&image, BLOCK + 9), 57);
        assert_eq!(word_at(&image, BLOCK + 12), 60);
        assert_eq!(word_at(&image, BLOCK + 15), 61);
        // The root is inode 1: a directory with 4 entries (., .., etc, dev)
        // and 4 links (., .. and the two subdirectories).
        let root = 57 * BLOCK + INODE_TRYTES;
        assert_eq!(word_at(&image, root), 1);
        assert_eq!(word_at(&image, root + 9), 4);
        assert_eq!(word_at(&image, root + 12), 2187);
        assert_eq!(word_at(&image, root + 15), 0o755);
        for time in 8..=10 {
            assert_eq!(word_at(&image, root + 3 * time), 1_765_324_800);
        }
        let root_block = word_at(&image, root + 33) as usize;
        assert_eq!(root_block, 61);
        // Its third record is "etc", after `.` in 9 trytes and `..` in 9: an
        // inode number, the length 9, the 3 of the name, 0, and the name.
        let etc = root_block * BLOCK + 18;
        assert_eq!(word_at(&image, etc), 2);
        let trytes: Vec<i16> = (3..9).map(|i| tryte_at(&image, etc + i)).collect();
        assert_eq!(trytes, [9, 3, 0, 101, 116, 99]);
        // The last, "dev", takes the rest of the block.
        assert_eq!(tryte_at(&image, etc + 9 + 3), 2187 - 27);
    }

    /// Names of every length, over several blocks, come back; and a target.
    #[test]
    fn records_fill_their_blocks() {
        let mut fs = Fs::new(400, 300);
        for n in 1..=255 {
            fs.add_file(&format!("/d/{}", "n".repeat(n)), &[n as u8])
                .unwrap();
        }
        fs.add_symlink("/l", "d/n").unwrap();
        assert!(fs.add_file(&"n".repeat(256), b"").is_err());
        assert!(fs.add_symlink("/m", "").is_err());
        assert!(fs.add_symlink("/m", &"t".repeat(1024)).is_err());
        let image = fs.image().unwrap();
        assert_eq!(check(&image), [""; 0]);
        for n in 1..=255 {
            let path = format!("/d/{}", "n".repeat(n));
            assert_eq!(read(&image, &path), Some(vec![n as u8]));
        }
        assert_eq!(read(&image, "/l").unwrap(), b"d/n");
    }

    #[test]
    fn a_link_is_a_second_name_of_one_inode() {
        let mut fs = Fs::new(100, 80);
        let inum = fs.add_file("/bin/test", b"x").unwrap();
        assert_eq!(fs.add_link("/bin/[", "/bin/test"), Ok(inum));
        assert_eq!(fs.inode(inum).nlink, 2);
        assert!(fs.add_link("/bin/[", "/bin/test").is_err());
        assert!(fs.add_link("/x", "/bin").is_err());
        assert!(fs.add_link("/x", "/missing").is_err());
    }

    #[test]
    fn large_files_use_the_indirect_block() {
        let mut fs = Fs::new(100, 40);
        let big = vec![7_u8; 13 * BLOCK + 1];
        fs.add_file("/big", &big).unwrap();
        let image = fs.image().unwrap();
        let ino = 57 * BLOCK + 2 * INODE_TRYTES;
        assert_eq!(word_at(&image, ino + 12), (13 * BLOCK + 1) as i64);
        let indirect = word_at(&image, ino + 33 + 3 * NDIRECT) as usize;
        assert_ne!(indirect, 0);
        let thirteenth = word_at(&image, indirect * BLOCK + 3) as usize;
        assert_eq!(tryte_at(&image, thirteenth * BLOCK), 7);
        let mut small = Fs::new(70, 40);
        small.add_file("/big", &big).unwrap();
        assert_eq!(small.image(), Err(FsError::Full));
        // Past the indirect block, two more levels.
        let mut huge = Fs::new(1700, 40);
        let octets: Vec<u8> = (0..1500 * BLOCK).map(|i| (i / BLOCK % 251) as u8).collect();
        huge.add_file("/huge", &octets).unwrap();
        let image = huge.image().unwrap();
        assert_eq!(check(&image), [""; 0]);
        let whole = read(&image, "/huge").unwrap() == octets;
        assert!(whole, "the file reads as it was written");
        // No room for the journal; and a map that it could not hold.
        assert_eq!(Fs::new(50, 40).image(), Err(FsError::Full));
        assert_eq!(Fs::new(9 * BLOCK + 1, 40).image(), Err(FsError::Full));
        let mut deep = Fs::new(100, 40);
        deep.add_file("/a/b/c", b"found").unwrap();
        let image = deep.image().unwrap();
        assert_eq!(read(&image, "/a/b/c").unwrap(), b"found");
        assert_eq!(read(&image, "/a/c"), None);
        assert_eq!(read(&image, "/a/b/c/d"), None);
    }

    /// A journal is done again only if its header is whole.
    #[test]
    fn a_journal_is_recovered() {
        let mut image = Fs::new(100, 80).image().unwrap();
        let put = |image: &mut [u8], at: usize, v: i64| {
            for (i, t) in word_trytes(v).iter().enumerate() {
                image[2 * (at + i)..][..2].copy_from_slice(&t.to_le_bytes());
            }
        };
        // Block 90 becomes ones: one block, the sequence 5, its number, and
        // the check that log.c computes: (1 × 1 000 001 + 5) × 1 000 001 + 90.
        for (n, v) in [1, 1_000_007_000_096, 5, 90].iter().enumerate() {
            put(&mut image, 2 * BLOCK + 3 * n, *v);
        }
        for i in 0..BLOCK {
            image[2 * (3 * BLOCK + i)] = 1;
        }
        assert_eq!(check(&image).len(), 1);
        let mut torn = image.clone();
        put(&mut torn, 2 * BLOCK + 9, 91);
        assert_eq!(recover(&mut torn), 0);
        assert_eq!(recover(&mut image), 1);
        assert_eq!(tryte_at(&image, 90 * BLOCK), 1);
        assert_eq!(tryte_at(&image, 91 * BLOCK - 1), 1);
        assert_eq!(recover(&mut image), 0);
        assert_eq!(check(&image), [""; 0]);
    }
}
