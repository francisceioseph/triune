//! Keys as a terminal sends them: the octets of a keysym, with the
//! modifiers that were held, so that the programs of Triune OS read keys
//! from a window as they read them from a terminal (ADR-0055).

/// Shift.
pub const SHIFT: u16 = 1;
/// Caps Lock.
pub const LOCK: u16 = 2;
/// Control.
pub const CONTROL: u16 = 4;
/// Alt, as most servers map it.
pub const MOD1: u16 = 8;
/// `AltGr`, as most servers map it.
pub const MOD5: u16 = 128;
/// The bits that say which group of the keyboard is in use.
const GROUPS: u16 = 0x6000;

/// The escape sequence or octet of a key that is not text.
fn special(sym: u32, shift: bool) -> Option<&'static [u8]> {
    Some(match sym {
        0xff08 => b"\x7f",             // BackSpace
        0xff09 if shift => b"\x1b[Z",  // Shift-Tab
        0xff09 => b"\t",               // Tab
        0xfe20 => b"\x1b[Z",           // ISO_Left_Tab
        0xff0d | 0xff8d => b"\r",      // Return, KP_Enter
        0xff1b => b"\x1b",             // Escape
        0xffff | 0xff9f => b"\x1b[3~", // Delete
        0xff63 | 0xff9e => b"\x1b[2~", // Insert
        0xff50 | 0xff95 => b"\x1b[H",  // Home
        0xff57 | 0xff9c => b"\x1b[F",  // End
        0xff51 | 0xff96 => b"\x1b[D",  // Left
        0xff52 | 0xff97 => b"\x1b[A",  // Up
        0xff53 | 0xff98 => b"\x1b[C",  // Right
        0xff54 | 0xff99 => b"\x1b[B",  // Down
        0xff55 | 0xff9a => b"\x1b[5~", // Prior
        0xff56 | 0xff9b => b"\x1b[6~", // Next
        _ => return None,
    })
}

/// The keysyms of 1987, one set for each part of ISO 8859 and some more, that are
/// letters or signs the fonts of Triune OS have: `keysymdef.h` gives them.
#[rustfmt::skip]
const OLD: [(u32, char); 138] = [
    (0x1a1, 'Ą'), (0x1a3, 'Ł'), (0x1a5, 'Ľ'), (0x1a6, 'Ś'), (0x1a9, 'Š'), (0x1aa, 'Ş'),
    (0x1ab, 'Ť'), (0x1ac, 'Ź'), (0x1ae, 'Ž'), (0x1af, 'Ż'), (0x1b1, 'ą'), (0x1b3, 'ł'),
    (0x1b5, 'ľ'), (0x1b6, 'ś'), (0x1b9, 'š'), (0x1ba, 'ş'), (0x1bb, 'ť'), (0x1bc, 'ź'),
    (0x1be, 'ž'), (0x1bf, 'ż'), (0x1c0, 'Ŕ'), (0x1c3, 'Ă'), (0x1c5, 'Ĺ'), (0x1c6, 'Ć'),
    (0x1c8, 'Č'), (0x1ca, 'Ę'), (0x1cc, 'Ě'), (0x1cf, 'Ď'), (0x1d0, 'Đ'), (0x1d1, 'Ń'),
    (0x1d2, 'Ň'), (0x1d5, 'Ő'), (0x1d8, 'Ř'), (0x1d9, 'Ů'), (0x1db, 'Ű'), (0x1de, 'Ţ'),
    (0x1e0, 'ŕ'), (0x1e3, 'ă'), (0x1e5, 'ĺ'), (0x1e6, 'ć'), (0x1e8, 'č'), (0x1ea, 'ę'),
    (0x1ec, 'ě'), (0x1ef, 'ď'), (0x1f0, 'đ'), (0x1f1, 'ń'), (0x1f2, 'ň'), (0x1f5, 'ő'),
    (0x1f8, 'ř'), (0x1f9, 'ů'), (0x1fb, 'ű'), (0x1fe, 'ţ'), (0x2a1, 'Ħ'), (0x2a6, 'Ĥ'),
    (0x2a9, 'İ'), (0x2ab, 'Ğ'), (0x2ac, 'Ĵ'), (0x2b1, 'ħ'), (0x2b6, 'ĥ'), (0x2b9, 'ı'),
    (0x2bb, 'ğ'), (0x2bc, 'ĵ'), (0x2c5, 'Ċ'), (0x2c6, 'Ĉ'), (0x2d5, 'Ġ'), (0x2d8, 'Ĝ'),
    (0x2dd, 'Ŭ'), (0x2de, 'Ŝ'), (0x2e5, 'ċ'), (0x2e6, 'ĉ'), (0x2f5, 'ġ'), (0x2f8, 'ĝ'),
    (0x2fd, 'ŭ'), (0x2fe, 'ŝ'), (0x3a2, 'ĸ'), (0x3a3, 'Ŗ'), (0x3a5, 'Ĩ'), (0x3a6, 'Ļ'),
    (0x3aa, 'Ē'), (0x3ab, 'Ģ'), (0x3ac, 'Ŧ'), (0x3b3, 'ŗ'), (0x3b5, 'ĩ'), (0x3b6, 'ļ'),
    (0x3ba, 'ē'), (0x3bb, 'ģ'), (0x3bc, 'ŧ'), (0x3bd, 'Ŋ'), (0x3bf, 'ŋ'), (0x3c0, 'Ā'),
    (0x3c7, 'Į'), (0x3cc, 'Ė'), (0x3cf, 'Ī'), (0x3d1, 'Ņ'), (0x3d2, 'Ō'), (0x3d3, 'Ķ'),
    (0x3d9, 'Ų'), (0x3dd, 'Ũ'), (0x3de, 'Ū'), (0x3e0, 'ā'), (0x3e7, 'į'), (0x3ec, 'ė'),
    (0x3ef, 'ī'), (0x3f1, 'ņ'), (0x3f2, 'ō'), (0x3f3, 'ķ'), (0x3f9, 'ų'), (0x3fd, 'ũ'),
    (0x3fe, 'ū'), (0x7af, '―'), (0x8bc, '≤'), (0x8bd, '≠'), (0x8be, '≥'), (0x8c2, '∞'),
    (0x8fb, '←'), (0x8fc, '↑'), (0x8fd, '→'), (0x8fe, '↓'), (0xaa9, '—'), (0xaaa, '–'),
    (0xaae, '…'), (0xabb, '‒'), (0xac9, '™'), (0xad0, '‘'), (0xad1, '’'), (0xad2, '“'),
    (0xad3, '”'), (0xad5, '‰'), (0xae6, '•'), (0xaf1, '†'), (0xaf2, '‡'), (0xafd, '‚'),
    (0xafe, '„'), (0xbc0, '¯'), (0x13bc, 'Œ'), (0x13bd, 'œ'), (0x13be, 'Ÿ'), (0x20ac, '€'),
];

/// The dead keys: the keysym, the accent alone, the letters it goes over and what
/// each becomes. They are those of the fonts of Triune OS.
const DEAD: [(u32, char, &str, &str); 14] = [
    (0xfe50, '`', "AEIOUaeiou", "ÀÈÌÒÙàèìòù"),
    (
        0xfe51,
        '\'',
        "AEIOUYaeiouyCcLlNnRrSsZz",
        "ÁÉÍÓÚÝáéíóúýĆćĹĺŃńŔŕŚśŹź",
    ),
    (
        0xfe52,
        '^',
        "AEIOUaeiouCcGgHhJjSsWwYy",
        "ÂÊÎÔÛâêîôûĈĉĜĝĤĥĴĵŜŝŴŵŶŷ",
    ),
    (0xfe53, '~', "ANOanoIiUu", "ÃÑÕãñõĨĩŨũ"),
    (0xfe54, '¯', "AaEeIiOoUu", "ĀāĒēĪīŌōŪū"),
    (0xfe55, '˘', "AaEeGgIiOoUu", "ĂăĔĕĞğĬĭŎŏŬŭ"),
    (0xfe56, '˙', "CcEeGgIZz", "ĊċĖėĠġİŻż"),
    (0xfe57, '"', "AEIOUaeiouyY", "ÄËÏÖÜäëïöüÿŸ"),
    (0xfe58, '°', "AaUu", "ÅåŮů"),
    (0xfe59, '˝', "OoUu", "ŐőŰű"),
    (0xfe5a, 'ˇ', "CcDdEeLlNnRrSsTtZz", "ČčĎďĚěĽľŇňŘřŠšŤťŽž"),
    (0xfe5b, '¸', "CcGgKkLlNnRrSsTt", "ÇçĢģĶķĻļŅņŖŗŞşŢţ"),
    (0xfe5c, '˛', "AaEeIiUu", "ĄąĘęĮįŲų"),
    (0xfe6e, ',', "SsTt", "ȘșȚț"),
];

/// The character of a keysym that is text: Latin-1 below 0x100, the old sets, and
/// Unicode from `0x0100_0000`.
fn character(sym: u32) -> Option<char> {
    match sym {
        0x20..=0x7e | 0xa0..=0xff => char::from_u32(sym),
        0x0100_0000..=0x0110_ffff => char::from_u32(sym - 0x0100_0000),
        0xffaa..=0xffb9 => char::from_u32(sym - 0xff80), // keypad * + , - . / 0 … 9
        _ => OLD
            .binary_search_by_key(&sym, |&(k, _)| k)
            .ok()
            .map(|i| OLD[i].1),
    }
}

/// The letter `c` in the other case, if that is one letter.
fn other_case(c: char) -> Option<char> {
    let one = |mut s: Box<dyn Iterator<Item = char>>| s.next().filter(|_| s.next().is_none());
    if c.is_lowercase() {
        one(Box::new(c.to_uppercase())).filter(|&u| u != c)
    } else if c.is_uppercase() {
        one(Box::new(c.to_lowercase()))
    } else {
        None
    }
}

/// The keysym that a key gives, of its keysyms as the server lists them: plain and
/// shifted, the same of the second group, and then both again with `AltGr`.
fn choose(syms: &[u32], state: u16) -> u32 {
    let at = |i: usize| syms.get(i).copied().filter(|&s| s != 0);
    let shift = usize::from(state & SHIFT != 0);
    let group = if state & GROUPS != 0 { 2 } else { 0 };
    let third = if state & MOD5 != 0 { 4 } else { 0 };
    // A key without a keysym for all that is held gives the one for less.
    [third + group, third, group, 0]
        .iter()
        .find_map(|&base| at(base + shift).or_else(|| at(base)))
        .unwrap_or(0)
}

/// What is typed: the dead key that waits for its letter, if there is one.
#[derive(Debug, Default)]
pub struct Keyboard {
    dead: Option<usize>,
}

impl Keyboard {
    /// The octets a terminal sends for a key with the keysyms `syms`, with the
    /// modifiers in `state`. Modifier keys themselves send nothing, and a dead key
    /// nothing until the next one: a letter gets the accent, a space or the same
    /// key gives it alone, and before anything else that is text it stands by
    /// itself.
    #[must_use]
    pub fn octets(&mut self, syms: &[u32], state: u16) -> Vec<u8> {
        let sym = choose(syms, state);
        let shift = state & SHIFT != 0;
        if let Some(seq) = special(sym, shift) {
            self.dead = None;
            return with_shift(seq, state);
        }
        let next = DEAD.iter().position(|d| d.0 == sym);
        let typed = character(sym).map(|c| match other_case(c) {
            Some(other) if state & LOCK != 0 => other,
            _ => c,
        });
        let Some(waiting) = self.dead else {
            self.dead = next;
            return typed.map_or_else(Vec::new, |c| octets(c, state));
        };
        let (_, accent, letters, become_) = DEAD[waiting];
        let mut out = Vec::new();
        if next.is_none() && typed.is_none() {
            return out; // a modifier: the dead key still waits
        }
        self.dead = None;
        if next == Some(waiting) || typed == Some(' ') {
            out.extend(accent.to_string().as_bytes());
        } else if let Some(c) =
            typed.and_then(|c| letters.chars().zip(become_.chars()).find(|&(l, _)| l == c))
        {
            out.extend(octets(c.1, state));
        } else {
            out.extend(accent.to_string().as_bytes());
            self.dead = next;
            if let Some(c) = typed {
                out.extend(octets(c, state));
            }
        }
        out
    }
}

/// The sequence of a key that is not text, with Alt and Shift.
fn with_shift(seq: &[u8], state: u16) -> Vec<u8> {
    let shift = state & SHIFT != 0;
    let mut out = Vec::new();
    if state & MOD1 != 0 {
        out.push(0x1b);
    }
    // With Shift, a key that moves selects: the sequence says so as xterm's
    // does, with the modifier 2.
    match seq {
        [0x1b, b'[', last @ b'A'..=b'H'] if shift => {
            out.extend([0x1b, b'[', b'1', b';', b'2', *last]);
        }
        [0x1b, b'[', page @ (b'5' | b'6'), b'~'] if shift => {
            out.extend([0x1b, b'[', *page, b';', b'2', b'~']);
        }
        _ => out.extend(seq),
    }
    out
}

/// The octets of the character `c`, with Alt and Control.
fn octets(c: char, state: u16) -> Vec<u8> {
    let mut out = Vec::new();
    if state & MOD1 != 0 {
        out.push(0x1b);
    }
    match c {
        ' ' | '@' | '2' if state & CONTROL != 0 => out.push(0),
        'a'..='z' | 'A'..='Z' | '[' | '\\' | ']' | '^' | '_' if state & CONTROL != 0 => {
            out.push(c as u8 & 0x1f);
        }
        '/' if state & CONTROL != 0 => out.push(0x1f),
        _ => out.extend(c.to_string().as_bytes()),
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    /// What one key sends.
    fn octets(plain: u32, shifted: u32, state: u16) -> Vec<u8> {
        Keyboard::default().octets(&[plain, shifted], state)
    }

    /// The keysyms of the key `a`, and of `1`.
    const A: (u32, u32) = (0x61, 0x41);
    const ONE: (u32, u32) = (0x31, 0x21);

    #[test]
    fn letters_and_shift() {
        assert_eq!(octets(A.0, A.1, 0), b"a");
        assert_eq!(octets(A.0, A.1, SHIFT), b"A");
        assert_eq!(octets(A.0, A.1, LOCK), b"A");
        assert_eq!(octets(A.0, A.1, LOCK | SHIFT), b"a");
        assert_eq!(octets(ONE.0, ONE.1, LOCK), b"1");
        assert_eq!(octets(ONE.0, ONE.1, SHIFT), b"!");
    }

    #[test]
    fn control_and_alt() {
        assert_eq!(octets(0x63, 0x43, CONTROL), [3]);
        assert_eq!(octets(0x64, 0x44, CONTROL | SHIFT), [4]);
        assert_eq!(octets(0x20, 0, CONTROL), [0]);
        assert_eq!(octets(0x78, 0x58, MOD1), b"\x1bx");
    }

    #[test]
    fn keys_that_are_not_text() {
        assert_eq!(octets(0xff52, 0, 0), b"\x1b[A");
        assert_eq!(octets(0xff08, 0, 0), b"\x7f");
        assert_eq!(octets(0xff0d, 0, 0), b"\r");
        assert_eq!(octets(0xff09, 0xfe20, SHIFT), b"\x1b[Z");
        assert_eq!(octets(0xffff, 0, 0), b"\x1b[3~");
        assert_eq!(octets(0xff53, 0, SHIFT), b"\x1b[1;2C");
        assert_eq!(octets(0xff57, 0, SHIFT), b"\x1b[1;2F");
        assert_eq!(octets(0xff56, 0, SHIFT), b"\x1b[6;2~");
        // Shift_L sends nothing.
        assert_eq!(octets(0xffe1, 0, 0), b"");
    }

    #[test]
    fn text_beyond_ascii_is_utf8() {
        assert_eq!(octets(0xe7, 0xc7, 0), "ç".as_bytes());
        assert_eq!(octets(0x0100_20ac, 0, 0), "€".as_bytes());
        assert_eq!(octets(0xffb7, 0, 0), b"7");
    }

    #[test]
    fn the_old_keysyms_are_in_order() {
        assert!(OLD.windows(2).all(|w| w[0].0 < w[1].0));
        assert_eq!(octets(0x1b1, 0x1a1, 0), "ą".as_bytes());
        assert_eq!(octets(0x20ac, 0, 0), "€".as_bytes());
        assert_eq!(octets(0xe7, 0xc7, LOCK), "Ç".as_bytes());
    }

    #[test]
    fn dead_keys_wait_for_a_letter() {
        const TILDE: [u32; 2] = [0xfe53, 0xfe52];
        for (_, _, letters, become_) in DEAD {
            assert_eq!(letters.chars().count(), become_.chars().count());
        }
        let mut k = Keyboard::default();
        let mut typed = |keys: &[(&[u32], u16)]| {
            let all: Vec<u8> = keys.iter().flat_map(|(s, m)| k.octets(s, *m)).collect();
            String::from_utf8(all).unwrap()
        };
        assert_eq!(typed(&[(&TILDE, 0), (&[A.0, A.1], 0)]), "ã");
        // Shift goes down between the two.
        let e = (&[0x65, 0x45][..], SHIFT);
        assert_eq!(typed(&[(&TILDE, SHIFT), (&[0xffe1], SHIFT), e]), "Ê");
        assert_eq!(typed(&[(&TILDE, 0), (&[0x20], 0)]), "~");
        assert_eq!(typed(&[(&TILDE, 0), (&TILDE, 0), (&[0x62], 0)]), "~b");
        assert_eq!(typed(&[(&TILDE, 0), (&[0x62], 0)]), "~b");
        // Escape takes it back.
        assert_eq!(
            typed(&[(&TILDE, 0), (&[0xff1b], 0), (&[A.0], 0)]),
            "\u{1b}a"
        );
    }

    #[test]
    fn alt_gr_and_the_second_group() {
        let key = [0x65, 0x45, 0x6c5, 0x6e5, 0x20ac, 0xa2];
        let mut k = Keyboard::default();
        assert_eq!(k.octets(&key, MOD5), "€".as_bytes());
        assert_eq!(k.octets(&key, MOD5 | SHIFT), "¢".as_bytes());
        assert_eq!(k.octets(&[A.0, A.1, 0, 0, 0, 0], MOD5), b"a");
        assert_eq!(k.octets(&[A.0, A.1, 0x62, 0x42], 0x2000), b"b");
    }
}
