//! # tdisplay: a window for TVM's screen
//!
//! `tdisplay` opens a window on an X server and shows pixels in it, with
//! only Rust's standard library: it speaks the X11 protocol itself, over
//! the Unix socket of `$DISPLAY` (ADR-0055). `tos run --display` uses it
//! to show the screen of the full platform (spec §9.8), and to send the
//! keys and the mouse of the window to the machine.
//!
//! | Module | Role |
//! |--------|------|
//! | [`wire`] | the bytes of the setup, the requests and the events |
//! | [`auth`] | the cookie of the `.Xauthority` file |
//! | [`keys`] | keys as the octets a terminal sends |
//!
//! It needs a `TrueColor` visual with 32 bits a pixel, which is what
//! servers on Linux give today, under X11 or `XWayland`.

pub mod auth;
pub mod keys;
pub mod wire;

use std::io::{self, Read, Write};
use std::os::unix::net::UnixStream;
use std::path::PathBuf;
use std::sync::mpsc::{self, Receiver, Sender};
use std::{env, fs, thread};

use wire::{Setup, XEvent};

/// What happened in the window.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Event {
    /// A key was typed: the octets a terminal would send for it.
    Keys(Vec<u8>),
    /// The pointer moved to (`x`, `y`).
    Move {
        /// The column, in 0 … width − 1.
        x: i64,
        /// The row, in 0 … height − 1.
        y: i64,
    },
    /// Button 1 (left), 2 (middle) or 3 (right) went down.
    Press {
        /// The column.
        x: i64,
        /// The row.
        y: i64,
        /// The button.
        button: i64,
    },
    /// A button went up.
    Release {
        /// The column.
        x: i64,
        /// The row.
        y: i64,
        /// The button.
        button: i64,
    },
    /// The wheel turned: 1 away from the user, −1 toward.
    Wheel {
        /// The column.
        x: i64,
        /// The row.
        y: i64,
        /// The direction.
        direction: i64,
    },
    /// The window must be drawn again.
    Expose,
    /// The window was closed, or the server went away.
    Close,
    /// The server reported an error, with its code.
    Error(u8),
}

/// A window of fixed size on the X server.
#[derive(Debug)]
pub struct Window {
    stream: UnixStream,
    setup: Setup,
    id: u32,
    gc: u32,
    width: u16,
    height: u16,
    /// What the window shows, to send only the rows that change.
    shown: Vec<u32>,
}

fn other(message: impl Into<String>) -> io::Error {
    io::Error::other(message.into())
}

/// The path of the socket and the number of display `name`, such as
/// `:0` or `unix:1.0`.
fn socket(name: &str) -> io::Result<(PathBuf, String)> {
    let (host, rest) = name
        .rsplit_once(':')
        .ok_or_else(|| other(format!("DISPLAY {name} has no ':'")))?;
    if !(host.is_empty() || host == "unix") {
        return Err(other(format!(
            "DISPLAY {name} is on another host; only a local X server is supported"
        )));
    }
    let number = rest.split('.').next().unwrap_or("");
    if number.is_empty() || !number.bytes().all(|b| b.is_ascii_digit()) {
        return Err(other(format!("DISPLAY {name} has no display number")));
    }
    Ok((
        PathBuf::from(format!("/tmp/.X11-unix/X{number}")),
        number.to_owned(),
    ))
}

/// The cookie of `.Xauthority` for display `number`, if there is one.
fn cookie(number: &str) -> Option<Vec<u8>> {
    let path = env::var_os("XAUTHORITY")
        .map(PathBuf::from)
        .or_else(|| env::var_os("HOME").map(|h| PathBuf::from(h).join(".Xauthority")))?;
    let file = fs::read(path).ok()?;
    let host = fs::read_to_string("/proc/sys/kernel/hostname")
        .or_else(|_| fs::read_to_string("/etc/hostname"))
        .unwrap_or_default();
    let entries = auth::parse(&file);
    auth::cookie(&entries, host.trim().as_bytes(), number).map(<[u8]>::to_vec)
}

/// Reads the next reply, passing over events. An error is an error.
fn reply(stream: &mut UnixStream) -> io::Result<Vec<u8>> {
    loop {
        let mut head = [0_u8; 32];
        stream.read_exact(&mut head)?;
        match head[0] {
            0 => return Err(other(format!("the X server reported error {}", head[1]))),
            1 => {
                let mut body = vec![0_u8; wire::reply_extra(&head)];
                stream.read_exact(&mut body)?;
                let mut all = head.to_vec();
                all.extend(body);
                return Ok(all);
            }
            _ => {}
        }
    }
}

/// The atom named `name`.
fn atom(stream: &mut UnixStream, name: &str) -> io::Result<u32> {
    stream.write_all(&wire::intern_atom(name))?;
    let r = reply(stream)?;
    Ok(u32::from_le_bytes([r[8], r[9], r[10], r[11]]))
}

/// The keysyms of each keycode, plain and shifted, from the minimum
/// keycode on.
fn keymap(stream: &mut UnixStream, setup: &Setup) -> io::Result<Vec<(u32, u32)>> {
    let count = setup.max_keycode - setup.min_keycode + 1;
    stream.write_all(&wire::get_keyboard_mapping(setup.min_keycode, count))?;
    let r = reply(stream)?;
    let per = usize::from(r[1]).max(1);
    let syms: Vec<u32> = r[32..]
        .chunks_exact(4)
        .map(|c| u32::from_le_bytes([c[0], c[1], c[2], c[3]]))
        .collect();
    Ok(syms
        .chunks(per)
        .map(|k| (k[0], k.get(1).copied().unwrap_or(0)))
        .collect())
}

impl Window {
    /// Opens a window of `width` × `height` named `title` on the server of
    /// `$DISPLAY`, and a thread that reads its events.
    ///
    /// # Errors
    ///
    /// Returns an error if there is no `$DISPLAY`, the server cannot be
    /// reached or refuses the connection, or its visual is not `TrueColor`
    /// with 32 bits a pixel.
    pub fn open(title: &str, width: u16, height: u16) -> io::Result<(Self, Receiver<Event>)> {
        let name = env::var("DISPLAY").map_err(|_| other("DISPLAY is not set"))?;
        let (path, number) = socket(&name)?;
        let mut stream =
            UnixStream::connect(&path).map_err(|e| other(format!("{}: {e}", path.display())))?;
        let cookie = cookie(&number);
        let request = match &cookie {
            Some(data) => wire::setup_request(auth::MIT_MAGIC_COOKIE, data),
            None => wire::setup_request(b"", b""),
        };
        stream.write_all(&request)?;
        let mut head = [0_u8; 8];
        stream.read_exact(&mut head)?;
        let mut all = vec![0_u8; wire::setup_length(&head)];
        all[..8].copy_from_slice(&head);
        stream.read_exact(&mut all[8..])?;
        let setup = wire::parse_setup(&all).map_err(other)?;
        if setup.visual_class != 4
            || setup.bits_per_pixel != 32
            || setup.masks != [0x00ff_0000, 0x0000_ff00, 0x0000_00ff]
        {
            return Err(other(format!(
                "the X server's visual is not TrueColor with 32 bits a pixel: {setup:?}"
            )));
        }
        let protocols = atom(&mut stream, "WM_PROTOCOLS")?;
        let delete = atom(&mut stream, "WM_DELETE_WINDOW")?;
        let keymap = keymap(&mut stream, &setup)?;
        let window = setup.id_base;
        let gc = setup.id_base + 1;
        let requests = [
            wire::create_window(window, setup.root, setup.root_depth, width, height),
            wire::change_property8(window, wire::WM_NAME, wire::STRING, title.as_bytes()),
            wire::change_property32(window, protocols, wire::ATOM, &[delete]),
            wire::change_property32(
                window,
                wire::WM_NORMAL_HINTS,
                wire::WM_SIZE_HINTS,
                &wire::fixed_size_hints(width, height),
            ),
            wire::create_gc(gc, window),
            wire::map_window(window),
        ];
        for r in requests {
            stream.write_all(&r)?;
        }
        let (sender, events) = mpsc::channel();
        let reader = stream.try_clone()?;
        let min = setup.min_keycode;
        thread::spawn(move || {
            read_events(reader, &sender, &keymap, min, delete, (width, height));
        });
        let me = Self {
            stream,
            setup,
            id: window,
            gc,
            width,
            height,
            shown: Vec::new(),
        };
        Ok((me, events))
    }

    /// Forgets what the window shows, so that [`Window::show`] sends every
    /// row: after an [`Event::Expose`].
    pub fn forget(&mut self) {
        self.shown.clear();
    }

    /// Shows `pixels`, `0x00RRGGBB` row by row, sending only the rows from
    /// the first that changed to the last.
    ///
    /// # Errors
    ///
    /// Returns the error of writing to the server.
    pub fn show(&mut self, pixels: &[u32]) -> io::Result<()> {
        let w = usize::from(self.width);
        let h = usize::from(self.height);
        if pixels.len() != w * h {
            return Err(other("the picture is not the window's size"));
        }
        let changed = |row: &usize| {
            self.shown.len() != pixels.len()
                || self.shown[row * w..(row + 1) * w] != pixels[row * w..(row + 1) * w]
        };
        let Some(first) = (0..h).find(changed) else {
            return Ok(());
        };
        let last = (first..h).rev().find(changed).unwrap_or(first);
        let strip = wire::rows_per_request(self.setup.max_request, self.width);
        let mut row = first;
        while row <= last {
            let rows = strip.min(last + 1 - row);
            let octets: Vec<u8> = pixels[row * w..(row + rows) * w]
                .iter()
                .flat_map(|&p| {
                    if self.setup.image_byte_order == 0 {
                        p.to_le_bytes()
                    } else {
                        p.to_be_bytes()
                    }
                })
                .collect();
            let y = i16::try_from(row).expect("a window's row fits");
            let request = wire::put_image(
                self.id,
                self.gc,
                self.width,
                y,
                self.setup.root_depth,
                &octets,
            );
            self.stream.write_all(&request)?;
            row += rows;
        }
        self.shown = pixels.to_vec();
        Ok(())
    }
}

/// Reads events until the server goes away, and sends them on.
fn read_events(
    mut stream: UnixStream,
    sender: &Sender<Event>,
    keymap: &[(u32, u32)],
    min_keycode: u8,
    delete: u32,
    (width, height): (u16, u16),
) {
    let clamp = |v: i16, size: u16| i64::from(v).clamp(0, i64::from(size) - 1);
    loop {
        let mut e = [0_u8; 32];
        if stream.read_exact(&mut e).is_err() {
            let _ = sender.send(Event::Close);
            return;
        }
        // A reply, which nothing asks for once the window is open, or a
        // generic event: pass over what follows it.
        if e[0] == 1 || e[0] & 0x7f == 35 {
            let mut rest = vec![0_u8; wire::reply_extra(&e)];
            if stream.read_exact(&mut rest).is_err() {
                let _ = sender.send(Event::Close);
                return;
            }
            continue;
        }
        let event = match wire::parse_event(&e) {
            XEvent::Key { keycode, state } => {
                let (plain, shifted) = keycode
                    .checked_sub(min_keycode)
                    .and_then(|i| keymap.get(usize::from(i)))
                    .copied()
                    .unwrap_or((0, 0));
                let octets = keys::octets(plain, shifted, state);
                (!octets.is_empty()).then_some(Event::Keys(octets))
            }
            XEvent::Button {
                press,
                button,
                x,
                y,
            } => {
                let (x, y) = (clamp(x, width), clamp(y, height));
                match (button, press) {
                    (1..=3, true) => Some(Event::Press {
                        x,
                        y,
                        button: i64::from(button),
                    }),
                    (1..=3, false) => Some(Event::Release {
                        x,
                        y,
                        button: i64::from(button),
                    }),
                    (4, true) => Some(Event::Wheel { x, y, direction: 1 }),
                    (5, true) => Some(Event::Wheel {
                        x,
                        y,
                        direction: -1,
                    }),
                    _ => None,
                }
            }
            XEvent::Motion { x, y } => Some(Event::Move {
                x: clamp(x, width),
                y: clamp(y, height),
            }),
            XEvent::Expose { count: 0 } => Some(Event::Expose),
            XEvent::ClientMessage { data } if data == delete => Some(Event::Close),
            XEvent::Error { code } => Some(Event::Error(code)),
            _ => None,
        };
        if let Some(event) = event {
            let close = event == Event::Close;
            if sender.send(event).is_err() || close {
                return;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn display_names() {
        let (path, n) = socket(":0").unwrap();
        assert_eq!(
            (path.to_str().unwrap(), n.as_str()),
            ("/tmp/.X11-unix/X0", "0")
        );
        assert_eq!(socket("unix:12.0").unwrap().1, "12");
        assert!(socket("example.org:0").is_err());
        assert!(socket("0").is_err());
        assert!(socket(":").is_err());
    }

    /// Opens a real window, shows a gradient, and closes it. It needs an X
    /// server: `cargo test -p tdisplay -- --ignored`.
    #[test]
    #[ignore = "needs an X server"]
    fn a_window_on_this_display() {
        let (mut w, events) = Window::open("tdisplay test", 64, 32).unwrap();
        let pixels: Vec<u32> = (0..64 * 32).map(|i| ((i % 64) * 4) << 8).collect();
        w.show(&pixels).unwrap();
        w.show(&pixels).unwrap();
        thread::sleep(std::time::Duration::from_millis(300));
        while let Ok(e) = events.try_recv() {
            assert!(!matches!(e, Event::Error(_)), "{e:?}");
        }
    }
}
