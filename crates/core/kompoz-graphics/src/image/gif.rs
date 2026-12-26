//! GIF files read (87a and 89a): their frames found without decoding them, a frame's pixels drawn over a canvas. As
//! browsers read them where files break the specification: the background color unused (transparent), the canvas grown
//! to the first frame, a frame cut short drawn as far as it goes.

use super::animation::{Disposal, FrameInfo, shown_duration};
use super::codec::{RgbaImage, size_ok};
use super::sample::Shrink;

pub(super) fn is_gif(bytes: &[u8]) -> bool {
    bytes.starts_with(b"GIF87a") || bytes.starts_with(b"GIF89a")
}

/// A color table: where it is in the file, its entries (3 bytes each).
#[derive(Clone, Copy)]
struct Palette {
    at: usize,
    entries: usize,
}

/// What a frame's pixels are drawn from.
struct FrameData {
    /// Its rectangle's whole size (what its pixels fill, row by row).
    width: u32,
    height: u32,
    palette: Option<Palette>,
    transparent: Option<u8>,
    interlaced: bool,
    /// Its LZW data: the minimum code size, then the sub-blocks.
    at: usize,
}

pub(super) struct Gif {
    pub(super) width: u32,
    pub(super) height: u32,
    /// As Android counts them (-1: forever).
    pub(super) repeat_count: i32,
    frames: Vec<(FrameInfo, FrameData)>,
}

fn le16(b: &[u8], at: usize) -> Option<u32> {
    Some(u16::from_le_bytes(b.get(at..at + 2)?.try_into().ok()?) as u32)
}

/// The sub-block at `at` and where the next one is (none: the terminator, or the file's end).
fn sub_block(b: &[u8], at: usize) -> Option<(&[u8], usize)> {
    let size = *b.get(at)? as usize;
    if size == 0 || at + 1 >= b.len() {
        return None;
    }
    let end = (at + 1 + size).min(b.len());
    Some((&b[at + 1..end], end))
}

/// Past the sub-blocks at `at` and their terminator.
fn skip_sub_blocks(b: &[u8], mut at: usize) -> usize {
    while let Some((_, next)) = sub_block(b, at) {
        at = next;
    }
    at + 1
}

/// A graphic control extension's: for the next frame only.
#[derive(Clone, Copy, Default)]
struct Control {
    disposal: Disposal,
    delay: u32,
    transparent: Option<u8>,
}

impl Gif {
    /// The file's frames found (the first only, if `first_only`); none for what isn't a GIF, or has no frame.
    pub(super) fn parse(b: &[u8], first_only: bool) -> Option<Gif> {
        if !is_gif(b) {
            return None;
        }
        let (mut width, mut height) = (le16(b, 6)?, le16(b, 8)?);
        let table = |flags: u8, at: usize| {
            (flags & 0x80 != 0).then(|| Palette { at, entries: 2usize << (flags & 7) }).filter(|p| p.at < b.len())
        };
        let global = table(*b.get(10)?, 13);
        let mut at = 13 + global.map_or(0, |p| p.entries * 3);
        let mut repeat_count = 0;
        let mut control = Control::default();
        let mut frames: Vec<(FrameInfo, FrameData)> = Vec::new();
        while let Some(&kind) = b.get(at) {
            match kind {
                0 => at += 1, // (a stray terminator)
                0x21 => {
                    let Some(&label) = b.get(at + 1) else { break };
                    at += 2;
                    match (label, sub_block(b, at)) {
                        (0xF9, Some((&[flags, low, high, transparent, ..], _))) => {
                            control = Control {
                                disposal: match flags >> 2 & 7 {
                                    2 => Disposal::Clear,
                                    3 | 4 => Disposal::Restore, // (4: what some writers put for 3)
                                    _ => Disposal::Keep,
                                },
                                delay: u16::from_le_bytes([low, high]) as u32 * 10,
                                transparent: (flags & 1 != 0).then_some(transparent),
                            };
                        }
                        (0xFF, Some((b"NETSCAPE2.0" | b"ANIMEXTS1.0", next))) => {
                            // How many times it is played AGAIN, 0 forever (as browsers and Android take it).
                            if let Some((&[1, low, high, ..], _)) = sub_block(b, next) {
                                repeat_count = match u16::from_le_bytes([low, high]) {
                                    0 => -1,
                                    n => n as i32,
                                };
                            }
                        }
                        (0x01, _) => control = Control::default(), // (a text, which nothing draws)
                        _ => {}
                    }
                    at = skip_sub_blocks(b, at);
                }
                0x2C => {
                    let Some(&flags) = b.get(at + 9) else { break };
                    let (x, y) = (le16(b, at + 1)?, le16(b, at + 3)?);
                    let (mut w, mut h) = (le16(b, at + 5)?, le16(b, at + 7)?);
                    if frames.is_empty() {
                        width = width.max(x + w);
                        height = height.max(y + h);
                    }
                    if w == 0 || h == 0 {
                        (w, h) = (width, height);
                    }
                    let local = table(flags, at + 10);
                    at += 10 + if flags & 0x80 != 0 { 6usize << (flags & 7) } else { 0 };
                    if at + 2 >= b.len() {
                        break;
                    }
                    let Control { disposal, delay, transparent } = std::mem::take(&mut control);
                    let (x, y) = (x.min(width), y.min(height));
                    let info = FrameInfo {
                        x,
                        y,
                        width: w.min(width - x),
                        height: h.min(height - y),
                        duration: shown_duration(delay),
                        disposal,
                    };
                    let interlaced = flags & 0x40 != 0;
                    let palette = local.or(global);
                    frames.push((info, FrameData { width: w, height: h, palette, transparent, interlaced, at }));
                    if first_only {
                        break;
                    }
                    at = skip_sub_blocks(b, at + 1);
                }
                _ => break, // (0x3B: its end; anything else is broken from here on)
            }
        }
        let ok = !frames.is_empty() && size_ok(width as u64, height as u64);
        ok.then_some(Gif { width, height, repeat_count, frames })
    }

    pub(super) fn frame_count(&self) -> usize {
        self.frames.len()
    }

    pub(super) fn frame(&self, i: usize) -> Option<FrameInfo> {
        self.frames.get(i).map(|f| f.0)
    }

    /// Frame `i` drawn over `canvas` (the GIF's size, RGBA), its transparent pixels left as they are; whether any of it
    /// could be read.
    pub(super) fn draw(&self, b: &[u8], i: usize, canvas: &mut [u8]) -> bool {
        let Some((info, frame)) = self.frames.get(i) else { return false };
        if !size_ok(frame.width as u64, frame.height as u64) {
            return false;
        }
        let colors = frame.colors(b);
        let canvas_width = self.width as usize;
        let (width, height) = (frame.width as usize, frame.height as usize);
        let (shown_width, shown_height) = (info.width as usize, info.height as usize);
        let mut rows = Rows { height, interlaced: frame.interlaced, pass: 0, y: 0 };
        let mut x = 0;
        let mut any = false;
        decode_lzw(b, frame.at, |index| {
            any = true;
            if x < shown_width && rows.y < shown_height && Some(index) != frame.transparent {
                let at = ((info.y as usize + rows.y) * canvas_width + info.x as usize + x) * 4;
                canvas[at..at + 4].copy_from_slice(&colors[index as usize]);
            }
            x += 1;
            if x < width {
                return true;
            }
            x = 0;
            // (Below the canvas nothing shows: the rest needn't be decoded.)
            rows.next() && (frame.interlaced || rows.y < shown_height)
        });
        any
    }

    /// The first frame over transparent (the canvas as it is after it, without the canvas), 1/`sample` the size: as
    /// [`draw`](Gif::draw) on a transparent canvas then [`scale_down`](super::scale_down) make it, to the bit; but its
    /// rows scaled down as they are decoded (an interlaced one's summed into the output's pixels as they come), the
    /// canvas never in memory. None where none of it can be read.
    pub(super) fn first_frame_sampled(&self, b: &[u8], sample: usize) -> Option<RgbaImage> {
        let (info, frame) = self.frames.first()?;
        if !size_ok(frame.width as u64, frame.height as u64) {
            return None;
        }
        let colors = frame.colors(b);
        let (canvas_width, canvas_height) = (self.width as usize, self.height as usize);
        let (width, height) = (frame.width as usize, frame.height as usize);
        let (shown_width, shown_height) = (info.width as usize, info.height as usize);
        let (left, top) = (info.x as usize, info.y as usize);
        let mut rows = Rows { height, interlaced: frame.interlaced, pass: 0, y: 0 };
        let mut x = 0;
        let mut any = false;
        if frame.interlaced {
            // (What isn't drawn is transparent: it adds nothing to the sums.)
            let mut out = Shrink::scattered(canvas_width, canvas_height, sample)?;
            decode_lzw(b, frame.at, |index| {
                any = true;
                if x < shown_width && rows.y < shown_height && Some(index) != frame.transparent {
                    out.pixel(left + x, top + rows.y, &colors[index as usize]);
                }
                x += 1;
                if x < width {
                    return true;
                }
                x = 0;
                rows.next()
            });
            return any.then(|| out.finish()).flatten();
        }
        let mut out = Shrink::new(canvas_width, canvas_height, sample)?;
        let mut line = vec![0u8; canvas_width * 4];
        (0..top).for_each(|_| out.row(&line));
        let mut done = 0;
        decode_lzw(b, frame.at, |index| {
            any = true;
            if x < shown_width && rows.y < shown_height && Some(index) != frame.transparent {
                let at = (left + x) * 4;
                line[at..at + 4].copy_from_slice(&colors[index as usize]);
            }
            x += 1;
            if x < width {
                return true;
            }
            x = 0;
            if rows.y < shown_height {
                out.row(&line);
                line.fill(0);
                done += 1;
            }
            // (Below the canvas nothing shows: the rest needn't be decoded.)
            rows.next() && rows.y < shown_height
        });
        // A row cut short drawn as far as it goes; transparent after it.
        if x > 0 && done < shown_height {
            out.row(&line);
            line.fill(0);
        }
        while !out.complete() {
            out.row(&line);
        }
        any.then(|| out.finish()).flatten()
    }
}

impl FrameData {
    /// Its color table's colors (past the table, or all without one: black).
    fn colors(&self, b: &[u8]) -> [[u8; 4]; 256] {
        let mut colors = [[0, 0, 0, 255]; 256];
        if let Some(p) = self.palette {
            let table = &b[p.at..b.len().min(p.at + p.entries * 3)];
            for (color, rgb) in colors.iter_mut().zip(table.as_chunks::<3>().0) {
                color[..3].copy_from_slice(rgb);
            }
        }
        colors
    }
}

/// The rows as the data has them: in order, or interlaced (each eighth, those halfway, ...).
struct Rows {
    height: usize,
    interlaced: bool,
    pass: usize,
    y: usize,
}

impl Rows {
    /// The next row; false after the last.
    fn next(&mut self) -> bool {
        if !self.interlaced {
            self.y += 1;
            return self.y < self.height;
        }
        const PASSES: [(usize, usize); 4] = [(0, 8), (4, 8), (2, 4), (1, 2)];
        self.y += PASSES[self.pass].1;
        while self.y >= self.height {
            if self.pass == 3 {
                return false;
            }
            self.pass += 1;
            self.y = PASSES[self.pass].0;
        }
        true
    }
}

/// The LZW data at `at` (its minimum code size, then sub-blocks) decoded, each color index given to `pixel` until it
/// says false, the data ends or breaks.
fn decode_lzw(b: &[u8], at: usize, mut pixel: impl FnMut(u8) -> bool) {
    const CODES: usize = 4096;
    let Some(&min_size @ 1..=8) = b.get(at) else { return };
    let clear = 1usize << min_size;
    let end = clear + 1;
    let mut prefix = [0u16; CODES];
    let mut suffix = [0u8; CODES];
    for (i, s) in suffix.iter_mut().enumerate().take(clear) {
        *s = i as u8;
    }
    // (A string comes out last pixel first; each code's is one longer than another's before it: CODES at most.)
    let mut stack = [0u8; CODES + 1];
    let (mut size, mut available) = (min_size as u32 + 1, clear + 2);
    let mut old: Option<usize> = None;
    let mut first = 0u8;
    let (mut bits, mut count) = (0u32, 0u32);
    let mut next = at + 1;
    while let Some((block, after)) = sub_block(b, next) {
        next = after;
        for &byte in block {
            bits |= (byte as u32) << count;
            count += 8;
            while count >= size {
                let code = (bits & ((1 << size) - 1)) as usize;
                bits >>= size;
                count -= size;
                if code == clear {
                    (size, available, old) = (min_size as u32 + 1, clear + 2, None);
                    continue;
                }
                // (One past the table: the last string and its own first pixel. Any further, or at first: broken.)
                if code == end || code > available || (code == available && old.is_none()) {
                    return;
                }
                let mut n = 0;
                let mut c = code;
                if code == available {
                    stack[0] = first;
                    n = 1;
                    c = old.unwrap_or(0);
                }
                while c > end {
                    stack[n] = suffix[c];
                    n += 1;
                    c = prefix[c] as usize;
                }
                first = suffix[c];
                stack[n] = first;
                n += 1;
                // (A full table stays as it is, its codes 12 bits, until it is cleared.)
                if let Some(old) = old
                    && available < CODES
                {
                    prefix[available] = old as u16;
                    suffix[available] = first;
                    available += 1;
                    if available == 1 << size && size < 12 {
                        size += 1;
                    }
                }
                old = Some(code);
                if !stack[..n].iter().rev().all(|&index| pixel(index)) {
                    return;
                }
            }
        }
    }
}
