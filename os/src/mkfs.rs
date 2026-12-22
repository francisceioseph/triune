//! The mkfs of Triune OS's file system (ADR-0029, ADR-0044): builds a disk
//! image from directories, files and devices.
//!
//! | Blocks | Contents |
//! |--------|----------|
//! | 0 | unused |
//! | 1 | the superblock: `magic`, `size`, `ninodes`, `inodestart`, `bmapstart`, `datastart` |
//! | `inodestart` … | inodes, 38 to a block, 19 words each |
//! | `bmapstart` … | the map of blocks, one tryte each: 0 free, 1 used |
//! | `datastart` … | data: directories and files |
//!
//! An inode holds `type`, `major`, `minor`, `nlink`, `size`, 13 block
//! numbers: 12 direct, then one indirect block of 729, and `mtime`, the
//! seconds since 1970 of the last change. A directory entry
//! is 27 trytes: an inode number and 24 octets of name. A file holds one
//! octet in each tryte. The image is written as tryte pairs (spec §9.8).

use std::collections::{BTreeMap, BTreeSet};

/// Trytes in a block: one page.
pub const BLOCK: usize = 2187;
/// The superblock's `magic`: the trytes 84, 70, 52, `TF4` in ASCII, the
/// format with a journal (ADR-0084).
pub const MAGIC: i64 = 20_147_243_322;
/// Blocks of the journal, without its header.
pub const LOG_BLOCKS: usize = 54;
/// Blocks of the map at most: one call of the kernel may change them all.
pub const MAP_BLOCKS: usize = 9;
/// The root directory's inode.
pub const ROOT: usize = 1;
/// Inodes in a block.
pub const IPB: usize = 38;
/// Trytes in an inode: 19 words.
pub const INODE_TRYTES: usize = 57;
/// Trytes in a directory entry.
pub const DIRENT_TRYTES: usize = 27;
/// Octets of a name.
pub const DIRSIZ: usize = 24;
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
}

#[derive(Clone, Debug)]
struct Inode {
    kind: Kind,
    major: i64,
    nlink: i64,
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
    /// A name is longer than 24 octets, or empty.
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
            nlink: 2,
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
            nlink: 1,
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

    /// Makes the directory `path` and its parents.
    ///
    /// # Errors
    ///
    /// Returns an error if a name is too long or a file is in the way.
    pub fn mkdir(&mut self, path: &str) -> Result<usize, FsError> {
        let (dir, name) = self.parent(path)?;
        self.subdir(dir, name)
    }

    /// Adds a file holding `octets`, one per tryte.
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
        self.inode(inum).data = octets.iter().map(|&o| i16::from(o)).collect();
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

    /// Adds a device file with the given major number.
    ///
    /// # Errors
    ///
    /// Returns an error if the path exists or the inodes run out.
    pub fn add_device(&mut self, path: &str, major: i64) -> Result<usize, FsError> {
        let (dir, name) = self.parent(path)?;
        if self.inode(dir).entries.contains_key(name) {
            return Err(FsError::Path(path.to_owned()));
        }
        let inum = self.alloc(Kind::Device)?;
        self.inode(inum).major = major;
        self.link(dir, name, inum);
        Ok(inum)
    }

    /// Writes the image: every block as 2187 tryte pairs.
    ///
    /// # Errors
    ///
    /// Returns [`FsError::Full`] if the data does not fit, a file is larger
    /// than 741 blocks, or the disk is too large for the journal.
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
        let put_word = |trytes: &mut [i16], at: usize, v: i64| {
            trytes[at..at + 3].copy_from_slice(&word_trytes(v));
        };

        for (inum, inode) in self.inodes.iter().enumerate() {
            let Some(inode) = inode else { continue };
            let mut data = inode.data.clone();
            if inode.kind == Kind::Dir {
                for name in &inode.order {
                    let mut entry = [0_i16; DIRENT_TRYTES];
                    entry[..3].copy_from_slice(&word_trytes(inode.entries[name] as i64));
                    for (i, b) in name.bytes().enumerate() {
                        entry[3 + i] = i16::from(b);
                    }
                    data.extend_from_slice(&entry);
                }
            }
            let nblocks = data.len().div_ceil(BLOCK);
            if nblocks > NDIRECT + NINDIRECT {
                return Err(FsError::Full);
            }
            let mut addrs = [0_i64; NDIRECT + 1];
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
            if !indirect.is_empty() {
                if next >= self.size {
                    return Err(FsError::Full);
                }
                addrs[NDIRECT] = next as i64;
                for (i, a) in indirect.iter().enumerate() {
                    put_word(&mut trytes, next * BLOCK + 3 * i, *a);
                }
                next += 1;
            }
            let at = (inodestart + inum / IPB) * BLOCK + (inum % IPB) * INODE_TRYTES;
            let fields = [
                inode.kind as i64,
                inode.major,
                0,
                inode.nlink,
                data.len() as i64,
            ];
            let time = [self.time];
            for (i, v) in fields.iter().chain(&addrs).chain(&time).enumerate() {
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
        if !(1..=3).contains(&words[0]) {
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
            .map(|i| own(word_at(image, at + 3 * (5 + i))))
            .collect();
        if let Some(b) = own(word_at(image, at + 3 * (5 + NDIRECT))) {
            blocks.extend((0..NINDIRECT).map(|i| own(word_at(image, b * BLOCK + 3 * i))));
        }
        let last = blocks
            .iter()
            .rposition(Option::is_some)
            .map_or(0, |i| i + 1);
        let trytes = usize::try_from(words[4]).unwrap_or(0);
        if last > trytes.div_ceil(BLOCK) || trytes > (NDIRECT + NINDIRECT) * BLOCK {
            wrong.push(format!(
                "inode {inum} of size {} has {last} blocks",
                words[4]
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
    let data = |inum: usize| -> Option<(i64, Vec<i16>)> {
        let (words, blocks) = inodes.get(&inum)?;
        let trytes = (0..usize::try_from(words[4]).ok()?)
            .map(|i| {
                let block = blocks.get(i / BLOCK).copied().flatten();
                block.map_or(0, |b| tryte_at(image, b * BLOCK + i % BLOCK))
            })
            .collect();
        Some((words[0], trytes))
    };
    let mut inum = ROOT;
    for name in path.split('/').filter(|n| !n.is_empty()) {
        let (1, entries) = data(inum)? else {
            return None;
        };
        let entry = entries.chunks_exact(DIRENT_TRYTES).find(|e| {
            let named = e[3..].iter().take_while(|&&t| t != 0);
            e[..3] != [0; 3] && named.map(|&t| i64::from(t)).eq(name.bytes().map(i64::from))
        })?;
        inum = usize::try_from(
            entry[..3]
                .iter()
                .rev()
                .fold(0, |acc, &t| acc * 19_683 + i64::from(t)),
        )
        .ok()?;
    }
    let (_, trytes) = data(inum)?;
    trytes.into_iter().map(|t| u8::try_from(t).ok()).collect()
}

/// What is wrong with the file system in `image`, in words; empty if every
/// rule of ADR-0029 holds:
///
/// - each block belongs to one file at most, and the map says which are used;
/// - the journal is empty (ADR-0084): [`recover`] empties it;
/// - each inode in use is reached from the root, and its `nlink` is how many
///   entries name it;
/// - each directory starts with `.` and `..`, and has no name twice.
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
        let Some((words, blocks)) = inodes.get(&dir).filter(|(w, _)| w[0] == 1) else {
            wrong.push(format!("directory {dir} is not one"));
            continue;
        };
        let trytes = usize::try_from(words[4]).unwrap_or(0);
        let mut names = BTreeSet::new();
        for (n, off) in (0..trytes).step_by(DIRENT_TRYTES).enumerate() {
            let tryte = |i: usize| {
                let block = blocks.get((off + i) / BLOCK).copied().flatten();
                block.map_or(0, |b| tryte_at(image, b * BLOCK + (off + i) % BLOCK))
            };
            let inum = (0..3)
                .rev()
                .fold(0, |acc, i| acc * 19_683 + i64::from(tryte(i)));
            let name: String = (3..DIRENT_TRYTES)
                .map(tryte)
                .take_while(|&t| t != 0)
                .map(|t| u8::try_from(t).map_or('\u{fffd}', char::from))
                .collect();
            let inum = usize::try_from(inum).unwrap_or(usize::MAX);
            let expected = [(".", dir), ("..", above)].get(n).copied();
            if expected.is_some_and(|e| e != (name.as_str(), inum)) {
                wrong.push(format!("entry {n} of directory {dir} is {name:?}, {inum}"));
            }
            if inum == 0 {
                continue;
            }
            *links.entry(inum).or_default() += 1;
            if !names.insert(name.clone()) {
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
        told(with(inode(4, 5), 99), "block 99 is marked 0");
        told(with(inode(4, 5), 3), "outside the data");
        told(with(inode(4, 4), 0), "inode 4 of size 0 has 1 blocks");
        let of_a = word_at(&good, inode(3, 5));
        told(with(inode(4, 5), of_a), "is of inodes 3 and 4");
        let of_d = usize::try_from(word_at(&good, inode(2, 5))).unwrap() * BLOCK;
        told(with(of_d, 4), "entry 0 of directory 2");
        told(
            with(of_d + 2 * DIRENT_TRYTES, 0),
            "inode 3 has 1 links and 0 names",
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
        old[2 * BLOCK + 4] = 51; // `TF3`: the format before ADR-0084
        assert!(!holds_this_format(&old));
    }

    #[test]
    fn the_magic_spells_tf4() {
        assert_eq!(word_trytes(MAGIC), [84, 70, 52]);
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
        assert_eq!(word_at(&image, root + 12), 4 * 27);
        assert_eq!(word_at(&image, root + 3 * 18), 1_765_324_800);
        let root_block = word_at(&image, root + 15) as usize;
        assert_eq!(root_block, 61);
        // Its third entry is "etc": an inode number, then the name.
        assert_eq!(word_at(&image, root_block * BLOCK + 2 * 27), 2);
        assert_eq!(
            tryte_at(&image, root_block * BLOCK + 2 * 27 + 3),
            i16::from(b'e')
        );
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
        let indirect = word_at(&image, ino + 15 + 3 * NDIRECT) as usize;
        assert_ne!(indirect, 0);
        let thirteenth = word_at(&image, indirect * BLOCK + 3) as usize;
        assert_eq!(tryte_at(&image, thirteenth * BLOCK), 7);
        let mut small = Fs::new(70, 40);
        small.add_file("/big", &big).unwrap();
        assert_eq!(small.image(), Err(FsError::Full));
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
