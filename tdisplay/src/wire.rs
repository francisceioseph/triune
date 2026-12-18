//! The bytes of the X11 protocol that `tdisplay` speaks: the setup, the
//! requests it sends and the events it reads. Every request is written in
//! the client's byte order, which here is always little-endian (`l`).
//!
//! The functions here only build and parse bytes, so tests check them
//! without an X server. The protocol is the X Window System Protocol,
//! version 11, of the X Consortium.

/// A request being built: its bytes, with the length filled in by
/// [`Request::finish`].
struct Request(Vec<u8>);

impl Request {
    /// A request with `opcode` and the byte that follows it.
    fn new(opcode: u8, data: u8) -> Self {
        Self(vec![opcode, data, 0, 0])
    }

    fn u8(mut self, v: u8) -> Self {
        self.0.push(v);
        self
    }

    fn u16(mut self, v: u16) -> Self {
        self.0.extend(v.to_le_bytes());
        self
    }

    fn i16(mut self, v: i16) -> Self {
        self.0.extend(v.to_le_bytes());
        self
    }

    fn u32(mut self, v: u32) -> Self {
        self.0.extend(v.to_le_bytes());
        self
    }

    /// `bytes`, padded with zeros to a multiple of 4.
    fn bytes(mut self, bytes: &[u8]) -> Self {
        self.0.extend(bytes);
        self.pad()
    }

    fn pad(mut self) -> Self {
        while self.0.len() % 4 != 0 {
            self.0.push(0);
        }
        self
    }

    /// The bytes, with the length in units of 4 octets at bytes 2 and 3.
    fn finish(self) -> Vec<u8> {
        let mut bytes = self.pad().0;
        let units = u16::try_from(bytes.len() / 4).expect("a request this small fits");
        bytes[2..4].copy_from_slice(&units.to_le_bytes());
        bytes
    }
}

/// The opening of a connection: little-endian, protocol 11.0, with an
/// authorization of `name` and `data`.
#[must_use]
pub fn setup_request(name: &[u8], data: &[u8]) -> Vec<u8> {
    let len = |b: &[u8]| u16::try_from(b.len()).unwrap_or(0);
    let mut out = vec![b'l', 0];
    out.extend(11_u16.to_le_bytes());
    out.extend(0_u16.to_le_bytes());
    out.extend(len(name).to_le_bytes());
    out.extend(len(data).to_le_bytes());
    out.extend([0, 0]);
    for part in [name, data] {
        out.extend(part);
        while out.len() % 4 != 0 {
            out.push(0);
        }
    }
    out
}

/// What the server says about itself, as far as `tdisplay` needs it.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Setup {
    /// The first identifier the client may use.
    pub id_base: u32,
    /// The bits of identifiers the client may set.
    pub id_mask: u32,
    /// The longest request, in units of 4 octets.
    pub max_request: u16,
    /// The order of the octets of a pixel: 0 least significant first.
    pub image_byte_order: u8,
    /// The smallest keycode.
    pub min_keycode: u8,
    /// The largest keycode.
    pub max_keycode: u8,
    /// The root window of the first screen.
    pub root: u32,
    /// The depth of the root window.
    pub root_depth: u8,
    /// The bits a pixel takes at the root's depth.
    pub bits_per_pixel: u8,
    /// The class of the root's visual: 4 is `TrueColor`.
    pub visual_class: u8,
    /// The bits of red, green and blue in a pixel of the root's visual.
    pub masks: [u32; 3],
}

fn u16_at(b: &[u8], at: usize) -> Option<u16> {
    Some(u16::from_le_bytes(b.get(at..at + 2)?.try_into().ok()?))
}

fn u32_at(b: &[u8], at: usize) -> Option<u32> {
    Some(u32::from_le_bytes(b.get(at..at + 4)?.try_into().ok()?))
}

const fn padded(n: usize) -> usize {
    n.div_ceil(4) * 4
}

/// The length of the server's answer to the setup, from its first 8
/// octets: those 8 and the rest.
#[must_use]
pub fn setup_length(head: &[u8; 8]) -> usize {
    8 + 4 * usize::from(u16::from_le_bytes([head[6], head[7]]))
}

/// Parses the server's answer to the setup.
///
/// # Errors
///
/// Returns the server's reason when it refuses the connection, or a
/// description of what is missing.
pub fn parse_setup(b: &[u8]) -> Result<Setup, String> {
    let short = || "the X server's setup is too short".to_owned();
    match b.first() {
        Some(1) => {}
        Some(0) => {
            let len = usize::from(*b.get(1).ok_or_else(short)?);
            let reason = b.get(8..8 + len).unwrap_or_default();
            return Err(format!(
                "the X server refused the connection: {}",
                String::from_utf8_lossy(reason).trim()
            ));
        }
        _ => return Err("the X server asks for more authentication".to_owned()),
    }
    let vendor = usize::from(u16_at(b, 24).ok_or_else(short)?);
    let formats = usize::from(*b.get(29).ok_or_else(short)?);
    let mut s = Setup {
        id_base: u32_at(b, 12).ok_or_else(short)?,
        id_mask: u32_at(b, 16).ok_or_else(short)?,
        max_request: u16_at(b, 26).ok_or_else(short)?,
        image_byte_order: *b.get(30).ok_or_else(short)?,
        min_keycode: *b.get(34).ok_or_else(short)?,
        max_keycode: *b.get(35).ok_or_else(short)?,
        ..Setup::default()
    };
    let formats_at = 40 + padded(vendor);
    let screen = formats_at + 8 * formats;
    s.root = u32_at(b, screen).ok_or_else(short)?;
    let root_visual = u32_at(b, screen + 32).ok_or_else(short)?;
    s.root_depth = *b.get(screen + 38).ok_or_else(short)?;
    let depths = *b.get(screen + 39).ok_or_else(short)?;
    for f in 0..formats {
        let at = formats_at + 8 * f;
        if b.get(at) == Some(&s.root_depth) {
            s.bits_per_pixel = *b.get(at + 1).ok_or_else(short)?;
        }
    }
    let mut at = screen + 40;
    for _ in 0..depths {
        let visuals = usize::from(u16_at(b, at + 2).ok_or_else(short)?);
        for v in 0..visuals {
            let visual = at + 8 + 24 * v;
            if u32_at(b, visual) == Some(root_visual) {
                s.visual_class = *b.get(visual + 4).ok_or_else(short)?;
                for (i, m) in s.masks.iter_mut().enumerate() {
                    *m = u32_at(b, visual + 8 + 4 * i).ok_or_else(short)?;
                }
            }
        }
        at += 8 + 24 * visuals;
    }
    Ok(s)
}

/// The events a window asks for: key presses, button presses and
/// releases, pointer motion, exposure and structure changes.
pub const EVENT_MASK: u32 = 0x0000_0001 | 0x0000_0004 | 0x0000_0008 | 0x0000_0040 | 0x0000_8000;

/// `CreateWindow` (1): a window `id` of `width` × `height` on `parent`,
/// with a black background and [`EVENT_MASK`].
#[must_use]
pub fn create_window(id: u32, parent: u32, depth: u8, width: u16, height: u16) -> Vec<u8> {
    Request::new(1, depth)
        .u32(id)
        .u32(parent)
        .i16(0)
        .i16(0)
        .u16(width)
        .u16(height)
        .u16(0)
        // InputOutput, the parent's visual.
        .u16(1)
        .u32(0)
        // background-pixel (0x2) and event-mask (0x800).
        .u32(0x0000_0802)
        .u32(0)
        .u32(EVENT_MASK)
        .finish()
}

/// `MapWindow` (8).
#[must_use]
pub fn map_window(id: u32) -> Vec<u8> {
    Request::new(8, 0).u32(id).finish()
}

/// `InternAtom` (16): the atom named `name`, made if it does not exist.
#[must_use]
pub fn intern_atom(name: &str) -> Vec<u8> {
    let len = u16::try_from(name.len()).expect("a short name");
    Request::new(16, 0)
        .u16(len)
        .u16(0)
        .bytes(name.as_bytes())
        .finish()
}

/// The atom `STRING`, which the protocol predefines.
pub const STRING: u32 = 31;
/// The atom `WM_NAME`.
pub const WM_NAME: u32 = 39;
/// The atom `WM_NORMAL_HINTS`.
pub const WM_NORMAL_HINTS: u32 = 40;
/// The atom `WM_SIZE_HINTS`.
pub const WM_SIZE_HINTS: u32 = 41;
/// The atom `ATOM`.
pub const ATOM: u32 = 4;

/// `ChangeProperty` (18), replacing `property` of `window` with octets.
#[must_use]
pub fn change_property8(window: u32, property: u32, kind: u32, data: &[u8]) -> Vec<u8> {
    Request::new(18, 0)
        .u32(window)
        .u32(property)
        .u32(kind)
        .u8(8)
        .u8(0)
        .u16(0)
        .u32(u32::try_from(data.len()).expect("a short property"))
        .bytes(data)
        .finish()
}

/// `ChangeProperty` (18), replacing `property` of `window` with 32-bit
/// values.
#[must_use]
pub fn change_property32(window: u32, property: u32, kind: u32, data: &[u32]) -> Vec<u8> {
    let mut r = Request::new(18, 0)
        .u32(window)
        .u32(property)
        .u32(kind)
        .u8(32)
        .u8(0)
        .u16(0)
        .u32(u32::try_from(data.len()).expect("a short property"));
    for &v in data {
        r = r.u32(v);
    }
    r.finish()
}

/// The `WM_SIZE_HINTS` of a window that keeps `width` × `height`: the
/// flags `PMinSize` (16) and `PMaxSize` (32), then the sizes, in the 18
/// values of the ICCCM.
#[must_use]
pub fn fixed_size_hints(width: u16, height: u16) -> [u32; 18] {
    let (w, h) = (u32::from(width), u32::from(height));
    let mut hints = [0; 18];
    hints[0] = 16 | 32;
    hints[5] = w;
    hints[6] = h;
    hints[7] = w;
    hints[8] = h;
    hints
}

/// `CreateGC` (55): a graphics context `id` for `drawable`, with every
/// value at its default.
#[must_use]
pub fn create_gc(id: u32, drawable: u32) -> Vec<u8> {
    Request::new(55, 0).u32(id).u32(drawable).u32(0).finish()
}

/// `GetKeyboardMapping` (101): the keysyms of `count` keycodes from
/// `first`.
#[must_use]
pub fn get_keyboard_mapping(first: u8, count: u8) -> Vec<u8> {
    Request::new(101, 0).u8(first).u8(count).u16(0).finish()
}

/// `PutImage` (72) in `ZPixmap` format: `rows` rows of `width` pixels of 32
/// bits, already in the server's byte order, at row `y` of `drawable`.
#[must_use]
pub fn put_image(drawable: u32, gc: u32, width: u16, y: i16, depth: u8, pixels: &[u8]) -> Vec<u8> {
    let rows = pixels.len() / (4 * usize::from(width));
    let head = Request::new(72, 2)
        .u32(drawable)
        .u32(gc)
        .u16(width)
        .u16(u16::try_from(rows).expect("a strip is short"))
        .i16(0)
        .i16(y)
        .u8(0)
        .u8(depth)
        .u16(0);
    let mut bytes = head.0;
    bytes.extend(pixels);
    let units = u16::try_from(bytes.len() / 4).expect("a strip fits a request");
    bytes[2..4].copy_from_slice(&units.to_le_bytes());
    bytes
}

/// The rows of `width` pixels that fit one `PutImage` when the longest
/// request is `max_request` units of 4 octets.
#[must_use]
pub fn rows_per_request(max_request: u16, width: u16) -> usize {
    // 24 octets of head, then 4 octets a pixel.
    ((usize::from(max_request) * 4 - 24) / (4 * usize::from(width))).max(1)
}

/// An event the window reads, as far as `tdisplay` uses it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum XEvent {
    /// A key went down: its keycode and the state of the modifiers.
    Key {
        /// The keycode.
        keycode: u8,
        /// Shift (1), Lock (2), Control (4) and Mod1 (8), among others.
        state: u16,
    },
    /// A button went down or up at (`x`, `y`) of the window. Buttons 4 and 5
    /// are the wheel.
    Button {
        /// Down or up.
        press: bool,
        /// 1 left, 2 middle, 3 right, 4 and 5 the wheel.
        button: u8,
        /// The column.
        x: i16,
        /// The row.
        y: i16,
    },
    /// The pointer moved to (`x`, `y`).
    Motion {
        /// The column.
        x: i16,
        /// The row.
        y: i16,
    },
    /// Part of the window must be drawn again; `count` more such events
    /// follow.
    Expose {
        /// How many more follow.
        count: u16,
    },
    /// A message from the window manager: its first value.
    ClientMessage {
        /// The first 32-bit value of its data.
        data: u32,
    },
    /// An error, with its code.
    Error {
        /// The code.
        code: u8,
    },
    /// Anything else.
    Other,
}

/// Parses an event, or an error, of 32 octets.
#[must_use]
pub fn parse_event(e: &[u8; 32]) -> XEvent {
    let i16_at = |at: usize| i16::from_le_bytes([e[at], e[at + 1]]);
    let u16_at = |at: usize| u16::from_le_bytes([e[at], e[at + 1]]);
    match e[0] & 0x7f {
        0 => XEvent::Error { code: e[1] },
        2 => XEvent::Key {
            keycode: e[1],
            state: u16_at(28),
        },
        4 | 5 => XEvent::Button {
            press: e[0] & 0x7f == 4,
            button: e[1],
            x: i16_at(24),
            y: i16_at(26),
        },
        6 => XEvent::Motion {
            x: i16_at(24),
            y: i16_at(26),
        },
        12 => XEvent::Expose { count: u16_at(16) },
        33 => XEvent::ClientMessage {
            data: u32::from_le_bytes([e[12], e[13], e[14], e[15]]),
        },
        _ => XEvent::Other,
    }
}

/// The octets of a reply after its first 32: its length field, in units
/// of 4 octets.
#[must_use]
pub fn reply_extra(head: &[u8; 32]) -> usize {
    4 * u32::from_le_bytes([head[4], head[5], head[6], head[7]]) as usize
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_setup_names_its_authorization() {
        let r = setup_request(b"MIT-MAGIC-COOKIE-1", &[7; 16]);
        assert_eq!(&r[..12], &[b'l', 0, 11, 0, 0, 0, 18, 0, 16, 0, 0, 0]);
        // 12 + 20 (18 padded) + 16.
        assert_eq!(r.len(), 48);
        assert_eq!(&r[12..30], b"MIT-MAGIC-COOKIE-1");
        assert_eq!(&r[32..48], &[7; 16]);
    }

    /// A setup with one format, one screen, one depth and one visual.
    fn setup_bytes() -> Vec<u8> {
        let mut b = vec![1, 0, 11, 0, 0, 0, 0, 0];
        b.extend(0_u32.to_le_bytes()); // release
        b.extend(0x0040_0000_u32.to_le_bytes()); // id base
        b.extend(0x001f_ffff_u32.to_le_bytes()); // id mask
        b.extend(0_u32.to_le_bytes()); // motion buffer
        b.extend(3_u16.to_le_bytes()); // vendor length
        b.extend(65535_u16.to_le_bytes()); // max request
        b.extend([1, 1, 0, 0, 32, 32, 8, 255]); // screens, formats, orders, keycodes
        b.extend([0; 4]);
        b.extend(b"XYZ\0"); // vendor, padded
        b.extend([24, 32, 32, 0, 0, 0, 0, 0]); // the format of depth 24
        b.extend(0x0000_0500_u32.to_le_bytes()); // root
        b.extend([0; 28]); // colormap … max maps
        b.extend(0x21_u32.to_le_bytes()); // root visual
        b.extend([0, 0, 24, 1]); // backing, save unders, depth, depths
        b.extend([24, 0, 1, 0, 0, 0, 0, 0]); // depth 24, one visual
        b.extend(0x21_u32.to_le_bytes());
        b.extend([4, 8, 0, 1]); // TrueColor
        for m in [0x00ff_0000_u32, 0x0000_ff00, 0x0000_00ff] {
            b.extend(m.to_le_bytes());
        }
        b.extend([0; 4]);
        let extra = u16::try_from((b.len() - 8) / 4).unwrap();
        b[6..8].copy_from_slice(&extra.to_le_bytes());
        b
    }

    #[test]
    fn the_setup_gives_the_root_and_its_visual() {
        let b = setup_bytes();
        assert_eq!(setup_length(&b[..8].try_into().unwrap()), b.len());
        let s = parse_setup(&b).unwrap();
        assert_eq!(s.id_base, 0x0040_0000);
        assert_eq!(s.max_request, 65535);
        assert_eq!((s.min_keycode, s.max_keycode), (8, 255));
        assert_eq!(s.root, 0x500);
        assert_eq!(
            (s.root_depth, s.bits_per_pixel, s.visual_class),
            (24, 32, 4)
        );
        assert_eq!(s.masks, [0x00ff_0000, 0x0000_ff00, 0x0000_00ff]);
    }

    #[test]
    fn a_refusal_gives_its_reason() {
        let mut b = vec![0, 8, 11, 0, 0, 0, 3, 0];
        b.extend(b"No auth!\0\0\0\0");
        assert_eq!(
            parse_setup(&b),
            Err("the X server refused the connection: No auth!".to_owned())
        );
    }

    #[test]
    fn requests_carry_their_length() {
        let w = create_window(0x40_0001, 0x500, 24, 640, 480);
        assert_eq!(w.len(), 40);
        assert_eq!(&w[..4], &[1, 24, 10, 0]);
        assert_eq!(&w[16..20], &[128, 2, 224, 1]); // 640 and 480
        assert_eq!(map_window(5), [8, 0, 2, 0, 5, 0, 0, 0]);
        let a = intern_atom("WM_PROTOCOLS");
        assert_eq!(a.len(), 20);
        assert_eq!(&a[..6], &[16, 0, 5, 0, 12, 0]);
        let p = change_property8(1, WM_NAME, STRING, b"TRIUNE");
        assert_eq!(p.len(), 32);
        assert_eq!(&p[20..24], &[6, 0, 0, 0]);
        let h = change_property32(
            1,
            WM_NORMAL_HINTS,
            WM_SIZE_HINTS,
            &fixed_size_hints(640, 480),
        );
        assert_eq!(h.len(), 24 + 72);
        assert_eq!(get_keyboard_mapping(8, 248), [101, 0, 2, 0, 8, 248, 0, 0]);
        assert_eq!(create_gc(2, 1).len(), 16);
    }

    #[test]
    fn images_go_in_strips() {
        let rows = rows_per_request(65535, 640);
        assert_eq!(rows, 102);
        let pixels = vec![0_u8; 640 * 4 * 2];
        let r = put_image(1, 2, 640, 10, 24, &pixels);
        assert_eq!(r.len(), 24 + 5120);
        assert_eq!(u16::from_le_bytes([r[2], r[3]]) as usize * 4, r.len());
        assert_eq!(&r[12..16], &[128, 2, 2, 0]);
        assert_eq!(&r[18..20], &[10, 0]);
    }

    #[test]
    fn events_are_read() {
        let mut e = [0_u8; 32];
        e[0] = 4;
        e[1] = 1;
        e[24..26].copy_from_slice(&100_i16.to_le_bytes());
        e[26..28].copy_from_slice(&(-2_i16).to_le_bytes());
        assert_eq!(
            parse_event(&e),
            XEvent::Button {
                press: true,
                button: 1,
                x: 100,
                y: -2
            }
        );
        e[0] = 2 | 0x80; // sent by another client
        e[1] = 38;
        e[28] = 5;
        assert_eq!(
            parse_event(&e),
            XEvent::Key {
                keycode: 38,
                state: 5
            }
        );
        e[0] = 0;
        e[1] = 8;
        assert_eq!(parse_event(&e), XEvent::Error { code: 8 });
    }
}
