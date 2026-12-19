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

/// The character of a keysym that is text: Latin-1 below 0x100, and
/// Unicode from `0x0100_0000`.
fn character(sym: u32) -> Option<char> {
    match sym {
        0x20..=0x7e | 0xa0..=0xff => char::from_u32(sym),
        0x0100_0000..=0x0110_ffff => char::from_u32(sym - 0x0100_0000),
        0xffaa..=0xffb9 => char::from_u32(sym - 0xff80), // keypad * + , - . / 0 … 9
        _ => None,
    }
}

/// The octets a terminal sends for a key whose keysyms are `plain` and
/// `shifted`, with the modifiers in `state`. Modifier keys themselves
/// send nothing.
#[must_use]
pub fn octets(plain: u32, shifted: u32, state: u16) -> Vec<u8> {
    let shift = state & SHIFT != 0;
    let letter = character(plain).is_some_and(|c| c.is_ascii_lowercase());
    let upper = shift != (state & LOCK != 0 && letter);
    let sym = if upper && shifted != 0 {
        shifted
    } else {
        plain
    };
    let mut out = Vec::new();
    if state & MOD1 != 0 {
        out.push(0x1b);
    }
    if let Some(seq) = special(sym, shift) {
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
        return out;
    }
    let Some(c) = character(sym) else {
        return Vec::new();
    };
    if state & CONTROL != 0 {
        match c {
            ' ' | '@' | '2' => out.push(0),
            'a'..='z' | 'A'..='Z' | '[' | '\\' | ']' | '^' | '_' => out.push(c as u8 & 0x1f),
            '/' => out.push(0x1f),
            _ => out.extend(c.to_string().as_bytes()),
        }
        return out;
    }
    out.extend(c.to_string().as_bytes());
    out
}

#[cfg(test)]
mod tests {
    use super::*;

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
}
