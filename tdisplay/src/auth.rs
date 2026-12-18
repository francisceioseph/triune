//! The authorization an X server asks for: a `MIT-MAGIC-COOKIE-1` from
//! the `.Xauthority` file.
//!
//! The file is a list of entries. Each entry is a family, as a big-endian
//! 16-bit number, then four counted strings: the address, the display
//! number, the name of the method, and its data. Each count is a
//! big-endian 16-bit number.

/// The family of an entry for a host's own displays.
const FAMILY_LOCAL: u16 = 256;
/// The family of an entry for any host.
const FAMILY_WILD: u16 = 65535;
/// The only method `tdisplay` knows.
pub const MIT_MAGIC_COOKIE: &[u8] = b"MIT-MAGIC-COOKIE-1";

/// One entry of the file.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Entry {
    /// The family.
    pub family: u16,
    /// The host's name, for a local entry.
    pub address: Vec<u8>,
    /// The display's number, in decimal digits.
    pub number: Vec<u8>,
    /// The method.
    pub name: Vec<u8>,
    /// The cookie.
    pub data: Vec<u8>,
}

/// The entries of a `.Xauthority` file, up to the first that is cut short.
#[must_use]
pub fn parse(mut b: &[u8]) -> Vec<Entry> {
    fn u16_of(b: &mut &[u8]) -> Option<u16> {
        let (head, rest) = b.split_first_chunk::<2>()?;
        *b = rest;
        Some(u16::from_be_bytes(*head))
    }
    fn counted(b: &mut &[u8]) -> Option<Vec<u8>> {
        let n = usize::from(u16_of(b)?);
        let s = b.get(..n)?.to_vec();
        *b = &b[n..];
        Some(s)
    }
    let mut entries = Vec::new();
    while !b.is_empty() {
        let entry = (|| {
            Some(Entry {
                family: u16_of(&mut b)?,
                address: counted(&mut b)?,
                number: counted(&mut b)?,
                name: counted(&mut b)?,
                data: counted(&mut b)?,
            })
        })();
        match entry {
            Some(e) => entries.push(e),
            None => break,
        }
    }
    entries
}

/// The cookie for display `number` of `host`: an entry of this host or of
/// any host, for this display or for any, else the first cookie for this
/// display.
#[must_use]
pub fn cookie<'a>(entries: &'a [Entry], host: &[u8], number: &str) -> Option<&'a [u8]> {
    let cookies = || entries.iter().filter(|e| e.name == MIT_MAGIC_COOKIE);
    let for_display = |e: &&Entry| e.number.is_empty() || e.number == number.as_bytes();
    let for_host =
        |e: &&Entry| e.family == FAMILY_WILD || (e.family == FAMILY_LOCAL && e.address == host);
    cookies()
        .filter(for_display)
        .find(for_host)
        .or_else(|| cookies().find(|e| e.number == number.as_bytes()))
        .map(|e| e.data.as_slice())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entry(family: u16, address: &[u8], number: &[u8], data: &[u8]) -> Vec<u8> {
        let mut b = family.to_be_bytes().to_vec();
        for s in [address, number, MIT_MAGIC_COOKIE, data] {
            b.extend(u16::try_from(s.len()).unwrap().to_be_bytes());
            b.extend(s);
        }
        b
    }

    #[test]
    fn the_cookie_of_this_host_and_display() {
        let mut file = entry(FAMILY_LOCAL, b"other", b"0", &[1; 16]);
        file.extend(entry(FAMILY_LOCAL, b"here", b"1", &[2; 16]));
        file.extend(entry(FAMILY_LOCAL, b"here", b"0", &[3; 16]));
        file.extend([0, 1, 0]); // cut short
        let entries = parse(&file);
        assert_eq!(entries.len(), 3);
        assert_eq!(cookie(&entries, b"here", "0"), Some(&[3; 16][..]));
        assert_eq!(cookie(&entries, b"here", "1"), Some(&[2; 16][..]));
        // No entry of this host for display 0: the first for display 0.
        assert_eq!(cookie(&entries, b"else", "0"), Some(&[1; 16][..]));
        assert_eq!(cookie(&entries, b"here", "2"), None);
    }

    #[test]
    fn a_wild_entry_serves_any_host() {
        let file = entry(FAMILY_WILD, b"", b"0", &[9; 16]);
        assert_eq!(cookie(&parse(&file), b"any", "0"), Some(&[9; 16][..]));
    }
}
