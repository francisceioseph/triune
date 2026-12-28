//! The screen and the pointer of the full platform (spec §9.8, ADR-0055).
//!
//! The screen shows a framebuffer kept in RAM, a tryte a pixel, and draws
//! into RAM by lists of commands: its blitter. It also shows a cursor over
//! the picture. The pointer keeps a queue of mouse events that the host
//! sends from another thread.

use std::collections::VecDeque;
use std::sync::mpsc::{self, Receiver, Sender};

use tisa::{Tryte, Word};

use crate::bus::{Bus, Ram};
use crate::device::Offset;

/// A small integer as a word.
fn small(v: i64) -> Word {
    Word::new(v.into()).expect("a small integer fits a word")
}

/// The pixels in a row of TVM's screen: 1024 = `0t111T0T1` (spec §9.8).
pub const WIDTH_PIXELS: i64 = 1024;
/// The rows of TVM's screen: 768 = `0t1001110`.
pub const HEIGHT_PIXELS: i64 = 768;

/// The offset of `WIDTH`.
pub const WIDTH: Offset = 0;
/// The offset of `HEIGHT`.
pub const HEIGHT: Offset = 3;
/// The offset of `BASE`.
pub const BASE: Offset = 6;
/// The offset of `LIST`.
pub const LIST: Offset = 9;
/// The offset of `COMMAND`.
pub const COMMAND: Offset = 12;
/// The offset of `STATUS`.
pub const STATUS: Offset = 15;
/// The offset of `CURSOR_X`.
pub const CURSOR_X: Offset = 18;
/// The offset of `CURSOR_Y`.
pub const CURSOR_Y: Offset = 21;
/// The offset of `CURSOR`.
pub const CURSOR: Offset = 24;

/// The operations of a list (spec §9.8).
pub mod op {
    /// Ends the list.
    pub const END: i64 = 0;
    /// Sets the target: address, stride, width, height.
    pub const TARGET: i64 = 1;
    /// Sets the source: address, stride, width, height.
    pub const SOURCE: i64 = 2;
    /// Fills a rectangle: x, y, w, h, color, weight.
    pub const FILL: i64 = 3;
    /// Copies a rectangle: sx, sy, w, h, x, y, weight.
    pub const COPY: i64 = 4;
    /// Draws a mask: address, w, h, x, y, fg, bg.
    pub const GLYPH: i64 = 5;
}

/// The side of the cursor's square, in pixels.
pub const CURSOR_SIDE: i64 = 16;
/// The trytes of the cursor's mask: 256 trits, nine to a tryte.
pub const CURSOR_TRYTES: usize = 29;

/// The largest weight: the new color replaces the old.
pub const OPAQUE: i64 = 27;

/// The channels of a pixel, red, green and blue, each in −13 … 13.
#[must_use]
pub fn channels(pixel: i64) -> [i64; 3] {
    let low = |v: i64| (v + 13).rem_euclid(27) - 13;
    let b = low(pixel);
    let rest = (pixel - b) / 27;
    let g = low(rest);
    let r = (rest - g) / 27;
    [r, g, b]
}

/// The pixel of channels `r`, `g` and `b`, each in −13 … 13.
#[must_use]
pub const fn pixel(r: i64, g: i64, b: i64) -> i64 {
    729 * r + 27 * g + b
}

/// `n` / 27, rounded to the nearest integer. 27 is odd, so there is no
/// tie (spec §9.8).
const fn round27(n: i64) -> i64 {
    (n + 13).div_euclid(27)
}

/// `new` drawn over `old` with weight `k` in 0 … 27.
#[must_use]
pub fn blend(new: i64, old: i64, k: i64) -> i64 {
    if k == OPAQUE {
        return new;
    }
    let (n, o) = (channels(new), channels(old));
    let c = |i: usize| round27(k * n[i] + (OPAQUE - k) * o[i]);
    pixel(c(0), c(1), c(2))
}

/// The channels of a pixel, each plus 13: digits in 0 … 26. A host divides
/// small numbers that are not negative fast, and many at once.
#[inline]
const fn digits(pixel: Tryte) -> [u32; 3] {
    let v = (pixel.value() as i32 + 9841) as u32; // 0 … 19 682
    [v / 729, v / 27 % 27, v % 27]
}

/// [`blend`], from the digits of `new`.
#[inline]
fn mix(new: [u32; 3], old: Tryte, k: u32) -> Tryte {
    // With n and o the channels, k·(n + 13) + (27 − k)·(o + 13) is
    // k·n + (27 − k)·o + 27·13, so the result is the digit of the blend.
    let old = digits(old);
    let c = |i: usize| (k * new[i] + (27 - k) * old[i] + 13) / 27;
    let v = 729 * c(0) + 27 * c(1) + c(2);
    Tryte::new(i128::from(v as i32 - 9841)).unwrap_or_default() // always in range
}

/// Trit `i` (0 … 8) of a tryte's value.
fn trit(mut v: i64, i: u32) -> i64 {
    for _ in 0..i {
        let t = (v + 1).rem_euclid(3) - 1;
        v = (v - t) / 3;
    }
    (v + 1).rem_euclid(3) - 1
}

/// Trit `i` of the mask whose trytes are `mask` (spec §9.8, masks).
fn mask_trit(mask: &[Tryte], i: usize) -> i64 {
    trit(mask[i / 9].value().into(), (i % 9) as u32)
}

/// A rectangle of pixels in RAM (spec §9.8, the blitter).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Surface {
    address: i64,
    stride: i64,
    width: i64,
    height: i64,
}

impl Surface {
    /// The trytes the surface covers: from its address to that of its last
    /// pixel.
    const fn span(self) -> i64 {
        (self.height - 1) * self.stride + self.width
    }

    /// The index in RAM of the surface's pixel (`x`, `y`), if all of the
    /// surface is RAM.
    fn index(self, ram: &Ram, x: i64, y: i64) -> Option<usize> {
        let first = self.address - ram.base().value();
        let last = first + self.span() - 1;
        if first < 0 || usize::try_from(last).ok()? >= ram.size() {
            return None;
        }
        usize::try_from(first + y * self.stride + x).ok()
    }
}

/// Why a list failed.
struct Failed;

/// Where a command reads its next word.
struct Words<'a> {
    ram: &'a Ram,
    at: i64,
}

impl Words<'_> {
    fn next(&mut self) -> Result<i64, Failed> {
        let addr = Word::new(self.at.into()).ok_or(Failed)?;
        let w = self.ram.read_word(addr).map_err(|_| Failed)?;
        self.at += 3;
        Ok(w.value())
    }
}

/// The columns or rows `lo .. hi` of a rectangle that start `start` from
/// the edge of a surface `size` long, and `from` in the source if there
/// is one: those inside both.
fn clip(len: i64, start: i64, size: i64, from: Option<(i64, i64)>) -> (i64, i64) {
    let mut lo = (-start).max(0);
    let mut hi = len.min(size - start);
    if let Some((s, ssize)) = from {
        lo = lo.max(-s);
        hi = hi.min(ssize - s);
    }
    (lo, hi)
}

/// The screen: `WIDTH`, `HEIGHT`, `BASE`, `LIST`, `COMMAND`, `STATUS` and
/// the cursor's registers at offsets 0 to 24 (spec §9.8). It is interrupt
/// source 4.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Screen {
    width: i64,
    height: i64,
    base: Word,
    list: Word,
    status: Word,
    cursor_x: Word,
    cursor_y: Word,
    cursor: Word,
}

impl Default for Screen {
    fn default() -> Self {
        Self::new(WIDTH_PIXELS, HEIGHT_PIXELS)
    }
}

impl Screen {
    /// A screen of `width` × `height` pixels.
    #[must_use]
    pub const fn new(width: i64, height: i64) -> Self {
        Self {
            width,
            height,
            base: Word::ZERO,
            list: Word::ZERO,
            status: Word::ZERO,
            cursor_x: Word::ZERO,
            cursor_y: Word::ZERO,
            cursor: Word::ZERO,
        }
    }

    /// Whether `offset` is a register.
    #[must_use]
    pub const fn has(offset: Offset) -> bool {
        matches!(
            offset,
            WIDTH | HEIGHT | BASE | LIST | COMMAND | STATUS | CURSOR_X | CURSOR_Y | CURSOR
        )
    }

    /// Reads a register.
    #[must_use]
    pub fn read(&self, offset: Offset) -> Word {
        match offset {
            WIDTH => small(self.width),
            HEIGHT => small(self.height),
            BASE => self.base,
            LIST => self.list,
            STATUS => self.status,
            CURSOR_X => self.cursor_x,
            CURSOR_Y => self.cursor_y,
            CURSOR => self.cursor,
            _ => Word::ZERO,
        }
    }

    /// Writes a register. A command runs the list at once; the result is
    /// whether it wrote RAM, which ends the hart's reservation.
    pub fn write(&mut self, offset: Offset, value: Word, ram: &mut Ram) -> bool {
        match offset {
            BASE => self.base = value,
            LIST => self.list = value,
            STATUS => self.status = Word::ZERO,
            CURSOR_X => self.cursor_x = value,
            CURSOR_Y => self.cursor_y = value,
            CURSOR => self.cursor = value,
            COMMAND if self.status == Word::ZERO && value == small(1) => {
                let (ok, wrote) = self.run(ram);
                self.status = small(if ok { 1 } else { -1 });
                return wrote;
            }
            _ => {}
        }
        false
    }

    /// Whether interrupt source 4 is pending: `STATUS` is not 0.
    #[must_use]
    pub fn pending(&self) -> bool {
        self.status != Word::ZERO
    }

    /// The screen as a surface.
    const fn surface(&self) -> Surface {
        Surface {
            address: self.base.value(),
            stride: self.width,
            width: self.width,
            height: self.height,
        }
    }

    /// Runs the list at `LIST`. Returns whether it ended without failing,
    /// and whether it wrote RAM.
    fn run(&self, ram: &mut Ram) -> (bool, bool) {
        let mut wrote = false;
        let ok = self.run_list(ram, &mut wrote).is_ok();
        (ok, wrote)
    }

    fn run_list(&self, ram: &mut Ram, wrote: &mut bool) -> Result<(), Failed> {
        if self.list.value() % 3 != 0 {
            return Err(Failed);
        }
        let mut target = self.surface();
        let mut source = self.surface();
        let mut at = self.list.value();
        loop {
            let mut words = Words { ram, at };
            let operation = words.next()?;
            let mut args = [0_i64; 7];
            let count = match operation {
                op::END => return Ok(()),
                op::TARGET | op::SOURCE => 4,
                op::FILL => 6,
                op::COPY | op::GLYPH => 7,
                _ => return Err(Failed),
            };
            for a in &mut args[..count] {
                *a = words.next()?;
            }
            at = words.at;
            match operation {
                op::TARGET | op::SOURCE => {
                    let [address, stride, width, height, ..] = args;
                    if width < 0 || height < 0 || stride < width {
                        return Err(Failed);
                    }
                    let s = Surface {
                        address,
                        stride,
                        width,
                        height,
                    };
                    if operation == op::TARGET {
                        target = s;
                    } else {
                        source = s;
                    }
                }
                op::FILL => *wrote |= fill(ram, target, &args)?,
                op::COPY => *wrote |= copy(ram, source, target, &args)?,
                _ => *wrote |= glyph(ram, target, &args)?,
            }
        }
    }

    /// The picture and the cursor, as the screen shows them now.
    #[must_use]
    pub fn picture(&self, ram: &Ram) -> Picture {
        let len = usize::try_from(self.width * self.height).unwrap_or(0);
        let pixels = range(ram, self.base.value(), len)
            .map_or_else(|| vec![Tryte::MIN; len], <[Tryte]>::to_vec);
        let cursor = (self.cursor != Word::ZERO)
            .then(|| range(ram, self.cursor.value(), CURSOR_TRYTES))
            .flatten()
            .map(|mask| Cursor {
                x: self.cursor_x.value(),
                y: self.cursor_y.value(),
                mask: (0..256).map(|i| mask_trit(mask, i) as i8).collect(),
            });
        Picture {
            width: self.width,
            height: self.height,
            pixels,
            cursor,
        }
    }
}

/// The `len` trytes of RAM from `address`, if they are all RAM.
fn range(ram: &Ram, address: i64, len: usize) -> Option<&[Tryte]> {
    let start = usize::try_from(address - ram.base().value()).ok()?;
    ram.as_slice().get(start..start.checked_add(len)?)
}

/// `FILL` x, y, w, h, color, weight.
fn fill(ram: &mut Ram, target: Surface, args: &[i64; 7]) -> Result<bool, Failed> {
    let [x, y, w, h, color, weight, _] = *args;
    if !(0..=OPAQUE).contains(&weight) {
        return Err(Failed);
    }
    let color = Tryte::new(color.into()).ok_or(Failed)?;
    let (x0, x1) = clip(w, x, target.width, None);
    let (y0, y1) = clip(h, y, target.height, None);
    if x0 >= x1 || y0 >= y1 {
        return Ok(false);
    }
    let first = target.index(ram, 0, 0).ok_or(Failed)?;
    for row in y0..y1 {
        let start = first + idx((y + row) * target.stride + x + x0);
        let line = ram.cells_mut(start, idx(x1 - x0));
        if weight == OPAQUE {
            line.fill(color);
        } else {
            let new = digits(color);
            for p in line {
                *p = mix(new, *p, weight as u32);
            }
        }
    }
    Ok(true)
}

/// `COPY` sx, sy, w, h, x, y, weight.
fn copy(ram: &mut Ram, source: Surface, target: Surface, args: &[i64; 7]) -> Result<bool, Failed> {
    let [sx, sy, width, height, x, y, weight] = *args;
    if !(0..=OPAQUE).contains(&weight) {
        return Err(Failed);
    }
    let (x0, x1) = clip(width, x, target.width, Some((sx, source.width)));
    let (y0, y1) = clip(height, y, target.height, Some((sy, source.height)));
    if x0 >= x1 || y0 >= y1 {
        return Ok(false);
    }
    let from = source.index(ram, 0, 0).ok_or(Failed)?;
    let to = target.index(ram, 0, 0).ok_or(Failed)?;
    let len = idx(x1 - x0);
    let rows: Vec<Vec<Tryte>> = (y0..y1)
        .map(|row| {
            let start = from + idx((sy + row) * source.stride + sx + x0);
            ram.as_slice()[start..start + len].to_vec()
        })
        .collect();
    for (row, pixels) in (y0..y1).zip(rows) {
        let start = to + idx((y + row) * target.stride + x + x0);
        let line = ram.cells_mut(start, len);
        if weight == OPAQUE {
            line.copy_from_slice(&pixels);
        } else {
            for (p, new) in line.iter_mut().zip(pixels) {
                *p = mix(digits(new), *p, weight as u32);
            }
        }
    }
    Ok(true)
}

/// `GLYPH` address, w, h, x, y, fg, bg.
fn glyph(ram: &mut Ram, target: Surface, args: &[i64; 7]) -> Result<bool, Failed> {
    let [address, width, height, x, y, fg, bg] = *args;
    let fg = Tryte::new(fg.into()).ok_or(Failed)?;
    let bg = Tryte::new(bg.into()).ok_or(Failed)?;
    let (x0, x1) = clip(width, x, target.width, None);
    let (y0, y1) = clip(height, y, target.height, None);
    if x0 >= x1 || y0 >= y1 {
        return Ok(false);
    }
    let mask = range(ram, address, idx(width * height).div_ceil(9))
        .ok_or(Failed)?
        .to_vec();
    let to = target.index(ram, 0, 0).ok_or(Failed)?;
    for row in y0..y1 {
        let start = to + idx((y + row) * target.stride + x + x0);
        let line = ram.cells_mut(start, idx(x1 - x0));
        for (p, col) in line.iter_mut().zip(x0..x1) {
            let bit = mask_trit(&mask, idx(row * width + col));
            if bit != 0 {
                *p = if bit > 0 { fg } else { bg };
            }
        }
    }
    Ok(true)
}

/// A count or index that clipping keeps at 0 or more.
fn idx(v: i64) -> usize {
    usize::try_from(v).expect("clipping keeps indices at 0 or more")
}

/// The cursor as the screen shows it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Cursor {
    /// The column of its corner.
    pub x: i64,
    /// The row of its corner.
    pub y: i64,
    /// Its 256 trits, row by row.
    pub mask: Vec<i8>,
}

/// What the screen shows: the framebuffer and the cursor.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Picture {
    /// The pixels in a row.
    pub width: i64,
    /// The rows.
    pub height: i64,
    /// The pixels, row by row; black where the framebuffer is not RAM.
    pub pixels: Vec<Tryte>,
    /// The cursor, if one is shown.
    pub cursor: Option<Cursor>,
}

/// The brightness 0 … 255 of a channel in −13 … 13: (c + 13) / 26 of the
/// brightest, rounded.
#[must_use]
pub fn brightness(c: i64) -> u32 {
    u32::try_from(((c + 13) * 255 + 13) / 26).expect("a channel is in −13 … 13")
}

/// [`rgb`] of each pixel from −9841 to 9841. Looking a pixel up is three
/// times as fast as computing it.
static RGB: [u32; 19_683] = {
    let mut table = [0; 19_683];
    let mut i = 0;
    while i < table.len() {
        let Some(pixel) = Tryte::new(i as i128 - 9841) else {
            panic!("the table has one entry for each tryte");
        };
        table[i] = rgb(pixel);
        i += 1;
    }
    table
};

/// A pixel as `0x00RRGGBB`.
#[must_use]
pub const fn rgb(pixel: Tryte) -> u32 {
    /// [`brightness`], from the digit of a channel.
    const fn light(digit: u32) -> u32 {
        (digit * 255 + 13) / 26
    }
    let [r, g, b] = digits(pixel);
    light(r) << 16 | light(g) << 8 | light(b)
}

impl Picture {
    /// The picture with the cursor over it, as `0x00RRGGBB`, row by row.
    #[must_use]
    pub fn to_rgb(&self) -> Vec<u32> {
        let look_up = |p: &Tryte| RGB[(i32::from(p.value()) + 9841) as usize];
        let mut out: Vec<u32> = self.pixels.iter().map(look_up).collect();
        if let Some(c) = &self.cursor {
            for (i, &t) in c.mask.iter().enumerate() {
                let i = i as i64;
                let (x, y) = (c.x + i % CURSOR_SIDE, c.y + i / CURSOR_SIDE);
                if t != 0 && (0..self.width).contains(&x) && (0..self.height).contains(&y) {
                    out[idx(y * self.width + x)] = if t > 0 { 0x00FF_FFFF } else { 0 };
                }
            }
        }
        out
    }
}

/// What happened to the mouse (spec §9.8, pointer).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PointerEvent {
    /// It moved to (`x`, `y`).
    Move {
        /// The column.
        x: i64,
        /// The row.
        y: i64,
    },
    /// Button 1 (left), 2 (middle) or 3 (right) went down at (`x`, `y`).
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
}

/// An event as the registers show it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
struct Shown {
    kind: i64,
    x: i64,
    y: i64,
    button: i64,
    buttons: i64,
}

/// The offset of `KIND`.
pub const KIND: Offset = 0;
/// The offset of `X`.
pub const X: Offset = 3;
/// The offset of `Y`.
pub const Y: Offset = 6;
/// The offset of `BUTTON`.
pub const BUTTON: Offset = 9;
/// The offset of `BUTTONS`.
pub const BUTTONS: Offset = 12;
/// The offset of `NEXT`.
pub const NEXT: Offset = 15;

/// How many events the pointer keeps before it merges moves.
pub const POINTER_QUEUE: usize = 243;

/// The pointer: `KIND`, `X`, `Y`, `BUTTON`, `BUTTONS` and `NEXT` at
/// offsets 0 to 15 (spec §9.8). It is interrupt source 3.
#[derive(Debug, Default)]
pub struct Pointer {
    queue: VecDeque<Shown>,
    /// Whether buttons 1, 2 and 3 are held.
    held: [bool; 3],
    events: Option<Receiver<PointerEvent>>,
}

impl Pointer {
    /// Another pointer in the same state, to which nobody gives events.
    #[must_use]
    pub fn copy(&self) -> Self {
        Self {
            queue: self.queue.clone(),
            held: self.held,
            events: None,
        }
    }

    /// Whether `offset` is a register.
    #[must_use]
    pub const fn has(offset: Offset) -> bool {
        matches!(offset, KIND | X | Y | BUTTON | BUTTONS | NEXT)
    }

    /// Reads a register.
    #[must_use]
    pub fn read(&self, offset: Offset) -> Word {
        let e = self.queue.front().copied().unwrap_or_default();
        small(match offset {
            KIND => e.kind,
            X => e.x,
            Y => e.y,
            BUTTON => e.button,
            BUTTONS => e.buttons,
            _ => 0,
        })
    }

    /// Writes a register: `NEXT` consumes the event.
    pub fn write(&mut self, offset: Offset, _value: Word) {
        if offset == NEXT {
            self.queue.pop_front();
        }
    }

    /// Whether interrupt source 3 is pending: `KIND` is not 0.
    #[must_use]
    pub fn pending(&self) -> bool {
        !self.queue.is_empty()
    }

    /// A sender for events from another thread, which [`Pointer::poll`]
    /// takes in.
    pub fn sender(&mut self) -> Sender<PointerEvent> {
        let (sender, receiver) = mpsc::channel();
        self.events = Some(receiver);
        sender
    }

    /// Takes in the events another thread sent.
    pub fn poll(&mut self) {
        let Some(receiver) = &self.events else {
            return;
        };
        let events: Vec<PointerEvent> = receiver.try_iter().collect();
        for e in events {
            self.push(e);
        }
    }

    /// Queues an event. When the queue is full, a move replaces a move at
    /// its end, or is dropped.
    pub fn push(&mut self, event: PointerEvent) {
        let mut hold = |button: i64, down: bool| {
            if let Some(h) = usize::try_from(button - 1)
                .ok()
                .and_then(|i| self.held.get_mut(i))
            {
                *h = down;
            }
        };
        let (kind, x, y, button) = match event {
            PointerEvent::Move { x, y } => (1, x, y, 0),
            PointerEvent::Press { x, y, button } => {
                hold(button, true);
                (2, x, y, button)
            }
            PointerEvent::Release { x, y, button } => {
                hold(button, false);
                (3, x, y, button)
            }
            PointerEvent::Wheel { x, y, direction } => (4, x, y, direction),
        };
        // Trit n − 1 for button n: 1, 3 and 9.
        let buttons = [1, 3, 9]
            .into_iter()
            .zip(self.held)
            .filter_map(|(v, h)| h.then_some(v))
            .sum();
        let shown = Shown {
            kind,
            x,
            y,
            button,
            buttons,
        };
        if kind == 1 && self.queue.len() >= POINTER_QUEUE {
            if let Some(last) = self.queue.back_mut().filter(|l| l.kind == 1) {
                *last = shown;
            }
            return;
        }
        self.queue.push_back(shown);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn w(v: i64) -> Word {
        small(v)
    }

    /// A RAM of three blocks of 3⁹ trytes from 0h1000 (= 19683).
    fn ram() -> Ram {
        Ram::new(w(19683), 3 * 19683)
    }

    /// Writes `words` from `at`.
    fn put(ram: &mut Ram, at: i64, words: &[i64]) {
        for (i, &v) in words.iter().enumerate() {
            ram.write_word(w(at + 3 * i as i64), w(v)).unwrap();
        }
    }

    fn get(ram: &Ram, at: i64) -> i64 {
        ram.read(w(at)).unwrap().value().into()
    }

    /// A screen of 8 × 4 at 0h1000, with its list at 0h2000 (= 39366).
    fn small_screen(ram: &mut Ram) -> Screen {
        let mut s = Screen::new(8, 4);
        s.write(BASE, w(19683), ram);
        s.write(LIST, w(39366), ram);
        s
    }

    fn run(s: &mut Screen, ram: &mut Ram, list: &[i64]) -> i64 {
        put(ram, 39366, list);
        s.write(STATUS, Word::ZERO, ram);
        s.write(COMMAND, w(1), ram);
        s.read(STATUS).value()
    }

    #[test]
    fn pixels_split_into_channels() {
        assert_eq!(channels(9841), [13, 13, 13]);
        assert_eq!(channels(-9841), [-13, -13, -13]);
        assert_eq!(channels(0), [0, 0, 0]);
        assert_eq!(channels(pixel(-11, -1, 13)), [-11, -1, 13]);
        assert_eq!(pixel(13, -13, -13), 9113);
        assert_eq!(rgb(Tryte::MAX), 0x00FF_FFFF);
        assert_eq!(rgb(Tryte::MIN), 0);
        assert_eq!(rgb(Tryte::ZERO), 0x0080_8080);
    }

    /// `rgb` and `mix` are fast forms of what `channels`, `brightness` and
    /// `blend` define: they agree on every pixel and every weight.
    #[test]
    fn the_fast_forms_agree_with_the_definitions() {
        for value in -9841..=9841 {
            let old = Tryte::new(value.into()).unwrap();
            let channels = channels(value);
            assert_eq!(digits(old).map(|d| i64::from(d) - 13), channels);
            let light = channels.map(brightness);
            assert_eq!(rgb(old), light[0] << 16 | light[1] << 8 | light[2]);
            assert_eq!(RGB[(value + 9841) as usize], rgb(old));
            // Each channel meets another one, and so every pair of values of
            // a channel is met.
            let new = pixel(channels[1], channels[2], channels[0]);
            let from = digits(Tryte::new(new.into()).unwrap());
            for k in 0..=OPAQUE {
                let mixed = mix(from, old, k as u32).value();
                assert_eq!(i64::from(mixed), blend(new, value, k));
            }
        }
    }

    #[test]
    fn blending_rounds_to_the_nearest() {
        let white = pixel(13, 13, 13);
        let black = pixel(-13, -13, -13);
        assert_eq!(blend(white, black, 27), white);
        assert_eq!(blend(white, black, 0), black);
        // (13·13 + 14·(−13)) / 27 = −13/27, which rounds to 0.
        assert_eq!(blend(white, black, 13), 0);
        // (14·13 + 13·(−13)) / 27 = 13/27, which rounds to 0 too.
        assert_eq!(blend(white, black, 14), 0);
        // (9·13 + 18·0) / 27 = 117/27 = 4.33…, which rounds to 4.
        assert_eq!(blend(white, 0, 9), pixel(4, 4, 4));
    }

    #[test]
    fn the_registers_read_back() {
        let mut ram = ram();
        let s = small_screen(&mut ram);
        assert_eq!(s.read(WIDTH), w(8));
        assert_eq!(s.read(HEIGHT), w(4));
        assert_eq!(s.read(BASE), w(19683));
        assert_eq!(s.read(COMMAND), Word::ZERO);
        assert!(Screen::has(CURSOR));
        assert!(!Screen::has(27));
        assert_eq!(Screen::default().read(WIDTH), w(1024));
    }

    #[test]
    fn fill_cuts_at_the_edges_and_blends() {
        let mut ram = ram();
        let mut s = small_screen(&mut ram);
        assert_eq!(
            run(&mut s, &mut ram, &[op::FILL, 6, -1, 5, 3, 100, 27, op::END]),
            1
        );
        assert!(s.pending());
        // Columns 6 and 7 of rows 0 and 1.
        let at = |ram: &Ram, x: i64, y: i64| get(ram, 19683 + 8 * y + x);
        let four = [(6, 0), (7, 1), (5, 0), (6, 2)].map(|(x, y)| at(&ram, x, y));
        assert_eq!(four, [100, 100, 0, 0]);
        let white = pixel(13, 13, 13);
        run(&mut s, &mut ram, &[op::FILL, 0, 3, 1, 1, white, 9, op::END]);
        assert_eq!(at(&ram, 0, 3), pixel(4, 4, 4));
        // An empty rectangle draws nothing, and is no failure.
        assert_eq!(
            run(&mut s, &mut ram, &[op::FILL, 0, 0, 0, 9, 5, 27, op::END]),
            1
        );
        assert_eq!(at(&ram, 0, 0), 0);
    }

    #[test]
    fn copy_may_overlap() {
        let mut ram = ram();
        let mut s = small_screen(&mut ram);
        put_row(&mut ram, &[1, 2, 3, 4, 5, 6, 7, 8]);
        // Move columns 0 … 5 of row 0 two to the right.
        assert_eq!(
            run(&mut s, &mut ram, &[op::COPY, 0, 0, 6, 1, 2, 0, 27, op::END]),
            1
        );
        let row: Vec<i64> = (0..8).map(|x| get(&ram, 19683 + x)).collect();
        assert_eq!(row, [1, 2, 1, 2, 3, 4, 5, 6]);
        // And back, two to the left.
        run(&mut s, &mut ram, &[op::COPY, 2, 0, 6, 1, 0, 0, 27, op::END]);
        let row: Vec<i64> = (0..8).map(|x| get(&ram, 19683 + x)).collect();
        assert_eq!(row, [1, 2, 3, 4, 5, 6, 5, 6]);
    }

    fn put_row(ram: &mut Ram, pixels: &[i64]) {
        for (i, &p) in pixels.iter().enumerate() {
            ram.write(w(19683 + i as i64), Tryte::new(p.into()).unwrap())
                .unwrap();
        }
    }

    #[test]
    fn copy_reads_from_a_source_surface() {
        let mut ram = ram();
        let mut s = small_screen(&mut ram);
        // An image of 2 × 2 at 0h3000 (= 59049): 7 8 / 9 10.
        for (i, p) in [7, 8, 9, 10].into_iter().enumerate() {
            ram.write(w(59049 + i as i64), Tryte::new(p).unwrap())
                .unwrap();
        }
        let list = [
            op::SOURCE,
            59049,
            2,
            2,
            2,
            op::COPY,
            0,
            0,
            2,
            2,
            7,
            3,
            27,
            op::END,
        ];
        assert_eq!(run(&mut s, &mut ram, &list), 1);
        // Only (7, 3) is inside the screen.
        assert_eq!(get(&ram, 19683 + 8 * 3 + 7), 7);
        assert_eq!(get(&ram, 19683 + 8 * 3 + 6), 0);
    }

    #[test]
    fn a_glyph_leaves_its_zeros() {
        let mut ram = ram();
        let mut s = small_screen(&mut ram);
        put_row(&mut ram, &[5, 5, 5]);
        // A mask of 3 × 1 at 59049: trits 1, −1, 0, so the tryte 1 − 3 = −2.
        ram.write(w(59049), Tryte::new(-2).unwrap()).unwrap();
        let list = [op::GLYPH, 59049, 3, 1, 0, 0, 100, -100, op::END];
        assert_eq!(run(&mut s, &mut ram, &list), 1);
        let row: Vec<i64> = (0..3).map(|x| get(&ram, 19683 + x)).collect();
        assert_eq!(row, [100, -100, 5]);
    }

    #[test]
    fn a_target_off_the_screen() {
        let mut ram = ram();
        let mut s = small_screen(&mut ram);
        let list = [
            op::TARGET,
            59049,
            4,
            2,
            2,
            op::FILL,
            0,
            0,
            9,
            9,
            3,
            27,
            op::END,
        ];
        assert_eq!(run(&mut s, &mut ram, &list), 1);
        let got: Vec<i64> = [0, 1, 2, 4, 5, 6]
            .iter()
            .map(|&i| get(&ram, 59049 + i))
            .collect();
        assert_eq!(got, [3, 3, 0, 3, 3, 0]);
    }

    #[test]
    fn lists_that_fail() {
        let mut ram = ram();
        let mut s = small_screen(&mut ram);
        // An unknown operation, after a fill that has drawn.
        assert_eq!(run(&mut s, &mut ram, &[op::FILL, 0, 0, 1, 1, 4, 27, 6]), -1);
        assert_eq!(get(&ram, 19683), 4);
        // A weight out of range.
        assert_eq!(
            run(&mut s, &mut ram, &[op::FILL, 0, 0, 1, 1, 4, 28, op::END]),
            -1
        );
        // A stride less than the width.
        assert_eq!(
            run(&mut s, &mut ram, &[op::TARGET, 59049, 1, 2, 2, op::END]),
            -1
        );
        // A target that is not RAM, when something is drawn.
        let list = [op::TARGET, 0, 2, 2, 2, op::FILL, 0, 0, 1, 1, 4, 27, op::END];
        assert_eq!(run(&mut s, &mut ram, &list), -1);
        // A list that is not a multiple of 3.
        s.write(LIST, w(39367), &mut ram);
        s.write(STATUS, Word::ZERO, &mut ram);
        s.write(COMMAND, w(1), &mut ram);
        assert_eq!(s.read(STATUS), w(-1));
        // A command while STATUS is not 0 is ignored.
        s.write(LIST, w(39366), &mut ram);
        s.write(COMMAND, w(1), &mut ram);
        assert_eq!(s.read(STATUS), w(-1));
    }

    #[test]
    fn the_picture_shows_the_cursor() {
        let mut ram = ram();
        let mut s = small_screen(&mut ram);
        // A cursor mask at 59049 whose first trit is 1 and second −1.
        ram.write(w(59049), Tryte::new(-2).unwrap()).unwrap();
        s.write(CURSOR, w(59049), &mut ram);
        s.write(CURSOR_X, w(6), &mut ram);
        s.write(CURSOR_Y, w(3), &mut ram);
        let p = s.picture(&ram);
        assert_eq!(p.pixels.len(), 32);
        let rgb = p.to_rgb();
        assert_eq!(rgb[8 * 3 + 6], 0x00FF_FFFF);
        assert_eq!(rgb[8 * 3 + 7], 0);
        assert_eq!(rgb[0], 0x0080_8080);
        // A framebuffer that is not RAM shows black.
        s.write(BASE, w(0), &mut ram);
        s.write(CURSOR, w(0), &mut ram);
        assert!(s.picture(&ram).to_rgb().iter().all(|&p| p == 0));
    }

    #[test]
    fn the_pointer_queues_events() {
        let mut p = Pointer::default();
        assert_eq!(p.read(KIND), Word::ZERO);
        assert!(!p.pending());
        let sender = p.sender();
        sender.send(PointerEvent::Move { x: 5, y: 6 }).unwrap();
        sender
            .send(PointerEvent::Press {
                x: 5,
                y: 6,
                button: 3,
            })
            .unwrap();
        sender
            .send(PointerEvent::Press {
                x: 5,
                y: 6,
                button: 1,
            })
            .unwrap();
        sender
            .send(PointerEvent::Release {
                x: 5,
                y: 6,
                button: 3,
            })
            .unwrap();
        sender
            .send(PointerEvent::Wheel {
                x: 5,
                y: 6,
                direction: -1,
            })
            .unwrap();
        p.poll();
        assert!(p.pending());
        let event = |p: &Pointer| [KIND, X, Y, BUTTON, BUTTONS].map(|o| p.read(o).value());
        assert_eq!(event(&p), [1, 5, 6, 0, 0]);
        p.write(NEXT, Word::ZERO);
        // Button 3 is trit 2: 9.
        assert_eq!(event(&p), [2, 5, 6, 3, 9]);
        p.write(NEXT, Word::ZERO);
        assert_eq!(event(&p), [2, 5, 6, 1, 10]);
        p.write(NEXT, Word::ZERO);
        assert_eq!(event(&p), [3, 5, 6, 3, 1]);
        p.write(NEXT, Word::ZERO);
        assert_eq!(event(&p), [4, 5, 6, -1, 1]);
        p.write(NEXT, Word::ZERO);
        assert!(!p.pending());
    }

    #[test]
    fn a_full_queue_merges_moves() {
        let mut p = Pointer::default();
        for i in 0..300 {
            p.push(PointerEvent::Move { x: i, y: 0 });
        }
        p.push(PointerEvent::Press {
            x: 1,
            y: 1,
            button: 1,
        });
        assert_eq!(p.queue.len(), POINTER_QUEUE + 1);
        assert_eq!(p.queue[POINTER_QUEUE - 1].x, 299);
        assert_eq!(p.queue[POINTER_QUEUE].kind, 2);
    }
}
