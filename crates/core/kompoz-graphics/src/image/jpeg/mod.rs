//! JPEG files decoded: baseline, extended sequential and progressive (Huffman coded, 8 bits), gray, YCbCr, RGB, CMYK
//! and YCCK, any sampling factors, at their full size or scaled down to 1/2, 1/4 or 1/8 as they are decoded (as
//! libjpeg's `scale_denom`: smaller inverse DCTs, the coefficients they don't need passed over).
//!
//! Damaged files give what can be read of them: a file cut short is gray from there on, one with restart markers goes
//! on from the next of them after a mistake, and a progressive one is as its scans before the mistake make it.

mod bits;
mod dct;
mod rows;
mod simd;

use super::codec::{RgbaImage, size_ok};
use super::jpeg_encoder::{
    AC_CHROMINANCE_BITS, AC_CHROMINANCE_VALUES, AC_LUMINANCE_BITS, AC_LUMINANCE_VALUES, DC_CHROMINANCE_BITS,
    DC_LUMINANCE_BITS, DC_VALUES,
};
use super::sample::Shrink;
use bits::{Bits, Huffman, ZIGZAG, find_marker};
use rows::{Samples, Scratch, Upsampling};
use std::ops::Range;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, RwLock};

/// Scans past this many aren't read (each may cost a pass over the whole picture, however small it is).
const MAX_SCANS: usize = 100;
/// What a missing part of the picture is.
const GRAY: [u8; 4] = [128, 128, 128, 255];
/// From this many pixels on, what can be done by several threads is.
const THREADED_PIXELS: usize = 1 << 22;
const MAX_THREADS: usize = 4;
/// About how many rows of units of a progressive picture a thread makes pixels at a time.
const PROGRESSIVE_BAND: usize = 16;

/// What a file's components are.
#[derive(Clone, Copy, PartialEq, Debug)]
enum Color {
    Gray,
    YCbCr,
    Rgb,
    /// Inverted, as Adobe writes it.
    Cmyk,
    /// The same, its CMY as YCbCr.
    Ycck,
}

struct Component {
    id: u8,
    /// Its blocks in a unit (an MCU).
    h: usize,
    v: usize,
    /// Its quantization table's number, and the table once its first scan starts (in zigzag order).
    table: usize,
    quantization: Option<[u16; 64]>,
    /// How many samples its blocks are decoded to.
    nx: usize,
    ny: usize,
    /// Its blocks' coefficients needed for that, from the first in zigzag order.
    coefficients: usize,
    /// Samples in a row, whole units; rows in a unit.
    stride: usize,
    unit_rows: usize,
    /// Its own blocks (a scan of it alone has no more).
    blocks_x: usize,
    blocks_y: usize,
    upsampling: Upsampling,
}

struct Frame {
    progressive: bool,
    color: Color,
    /// The pixels made, scaled down.
    out_width: usize,
    out_height: usize,
    /// A unit's, and how many units there are.
    unit_width: usize,
    unit_height: usize,
    units_x: usize,
    units_y: usize,
    components: Vec<Component>,
}

impl Frame {
    /// How many of a unit's last rows wait for the next unit's samples.
    fn waiting(&self) -> usize {
        self.components.iter().any(|c| matches!(c.upsampling, Upsampling::Triangle { high: true, .. })) as usize
    }
}

/// What a frame header says.
struct Header {
    progressive: bool,
    width: usize,
    height: usize,
    /// Each component's id, sampling factors and quantization table.
    components: Vec<(u8, usize, usize, usize)>,
}

impl Header {
    fn parse(code: u8, body: &[u8]) -> Option<Header> {
        let &[8, h1, h0, w1, w0, count, ref rest @ ..] = body else { return None };
        if !(1..=4).contains(&count) || rest.len() != count as usize * 3 {
            return None;
        }
        let mut components = Vec::new();
        for &[id, sampling, table] in rest.as_chunks::<3>().0 {
            let (h, v) = (sampling as usize >> 4, sampling as usize & 15);
            if !(1..=4).contains(&h) || !(1..=4).contains(&v) || table > 3 {
                return None;
            }
            components.push((id, h, v, table as usize));
        }
        if let [only] = &mut components[..] {
            (only.1, only.2) = (1, 1); // (a component alone isn't subsampled, whatever it says)
        }
        let (width, height) = (u16::from_be_bytes([w1, w0]) as usize, u16::from_be_bytes([h1, h0]) as usize);
        size_ok(width as u64, height as u64).then_some(Header { progressive: code == 0xC2, width, height, components })
    }

    /// The frame decoded to 1/`scale` (1, 2, 4 or 8) of its size.
    fn frame(self, scale: usize, adobe: Option<u8>) -> Frame {
        let color = match (self.components.len(), adobe) {
            // (Two: gray and something there is no telling of.)
            (1 | 2, _) => Color::Gray,
            (3, _) if self.components.iter().map(|c| c.0).eq(*b"RGB") => Color::Rgb,
            (3, Some(0)) => Color::Rgb,
            (3, _) => Color::YCbCr,
            (_, Some(2)) => Color::Ycck,
            _ => Color::Cmyk,
        };
        let most = |f: fn(&(u8, usize, usize, usize)) -> usize| self.components.iter().map(f).max().unwrap_or(1);
        let (h_most, v_most) = (most(|c| c.1), most(|c| c.2));
        let (units_x, units_y) = (self.width.div_ceil(8 * h_most), self.height.div_ceil(8 * v_most));
        let (unit_width, unit_height) = (8 * h_most / scale, 8 * v_most / scale);
        // Subsampled components are scaled down less, as far as that takes them to the size wanted.
        let samples = |factor: usize, size: usize| [8, 4, 2].into_iter().find(|n| n * factor <= size).unwrap_or(1);
        let component = |&(id, h, v, table): &(u8, usize, usize, usize)| {
            let (nx, ny) = (samples(h, unit_width), samples(v, unit_height));
            let upsampling = match (h * nx, v * ny) {
                (w, h) if (w, h) == (unit_width, unit_height) => Upsampling::None,
                (w, h) if unit_width.is_multiple_of(w) && unit_height.is_multiple_of(h) => {
                    match (unit_width / w, unit_height / h) {
                        (x @ 1..=2, y @ 1..=2) => Upsampling::Triangle { wide: x == 2, high: y == 2 },
                        _ => Upsampling::Nearest,
                    }
                }
                _ => Upsampling::Nearest,
            };
            Component {
                id,
                h,
                v,
                table,
                quantization: None,
                nx,
                ny,
                coefficients: dct::coefficients(nx, ny),
                stride: units_x * h * nx,
                unit_rows: v * ny,
                blocks_x: (self.width * h).div_ceil(8 * h_most),
                blocks_y: (self.height * v).div_ceil(8 * v_most),
                upsampling,
            }
        };
        Frame {
            progressive: self.progressive,
            color,
            out_width: self.width.div_ceil(scale),
            out_height: self.height.div_ceil(scale),
            unit_width,
            unit_height,
            units_x,
            units_y,
            components: self.components.iter().map(component).collect(),
        }
    }
}

/// The tables read so far.
#[derive(Default)]
struct Tables {
    quantization: [Option<[u16; 64]>; 4],
    dc: [Option<Arc<Huffman>>; 4],
    ac: [Option<Arc<Huffman>>; 4],
    restart_interval: usize,
    /// Adobe's color transform.
    adobe: Option<u8>,
}

impl Tables {
    /// A segment's contents, if it is one of tables (others passed over); none if it is malformed.
    fn read(&mut self, code: u8, mut body: &[u8]) -> Option<()> {
        match code {
            0xDB => {
                while let [info, rest @ ..] = body {
                    let table = self.quantization.get_mut((info & 15) as usize)?;
                    let values;
                    (values, body) = match info >> 4 {
                        0 => {
                            let (values, rest) = rest.split_first_chunk::<64>()?;
                            (values.map(u16::from), rest)
                        }
                        1 => {
                            let (values, rest) = rest.split_first_chunk::<128>()?;
                            let pairs = values.as_chunks::<2>().0;
                            (std::array::from_fn(|i| u16::from_be_bytes(pairs[i])), rest)
                        }
                        _ => return None,
                    };
                    *table = Some(values);
                }
            }
            0xC4 => {
                while let [info, rest @ ..] = body {
                    let (counts, rest) = rest.split_first_chunk::<16>()?;
                    let (symbols, rest) = rest.split_at_checked(counts.iter().map(|&n| n as usize).sum())?;
                    let tables = match info >> 4 {
                        0 if symbols.iter().all(|&s| s < 16) => &mut self.dc,
                        1 => &mut self.ac,
                        _ => return None,
                    };
                    *tables.get_mut((info & 15) as usize)? = Some(Arc::new(Huffman::new(counts, symbols)?));
                    body = rest;
                }
            }
            0xDD => self.restart_interval = u16::from_be_bytes(body.try_into().ok()?) as usize,
            0xEE => {
                if let [b'A', b'd', b'o', b'b', b'e', _, _, _, _, _, _, transform, ..] = body {
                    self.adobe = Some(*transform);
                }
            }
            _ => {}
        }
        Some(())
    }

    /// A Huffman table by its number; where the file has none, the standard's (as motion JPEG frames leave out).
    fn huffman(&self, ac: bool, n: usize) -> Option<Arc<Huffman>> {
        let tables = if ac { &self.ac } else { &self.dc };
        if let Some(table) = tables.get(n)? {
            return Some(table.clone());
        }
        let (counts, symbols): (_, &[u8]) = match (ac, n) {
            (false, 0) => (&DC_LUMINANCE_BITS, &DC_VALUES),
            (false, 1) => (&DC_CHROMINANCE_BITS, &DC_VALUES),
            (true, 0) => (&AC_LUMINANCE_BITS, &AC_LUMINANCE_VALUES),
            (true, 1) => (&AC_CHROMINANCE_BITS, &AC_CHROMINANCE_VALUES),
            _ => return None,
        };
        Huffman::new(counts, symbols).map(Arc::new)
    }
}

/// A scan header: its components (by index) with the numbers of their DC and AC tables, and for a progressive file
/// its band of coefficients and its bits (the last scan's lowest, its own lowest).
struct Scan {
    components: Vec<(usize, usize, usize)>,
    band: (usize, usize),
    high: u32,
    low: u32,
}

impl Scan {
    fn parse(body: &[u8], frame: &Frame) -> Option<Scan> {
        let (&count, rest) = body.split_first()?;
        let (list, rest) = rest.split_at_checked(count as usize * 2)?;
        let &[start, end, approximation] = rest else { return None };
        let mut components: Vec<(usize, usize, usize)> = Vec::new();
        for &[id, tables] in list.as_chunks::<2>().0 {
            let index = frame.components.iter().position(|c| c.id == id)?;
            if components.iter().any(|c| c.0 == index) {
                return None;
            }
            components.push((index, tables as usize >> 4, tables as usize & 15));
        }
        let band = (start as usize, end as usize);
        let (high, low) = (approximation as u32 >> 4, approximation as u32 & 15);
        let possible = match band {
            _ if components.is_empty() => false,
            _ if !frame.progressive => true,
            (0, end) => end == 0 && low < 14,
            (start, end) => components.len() == 1 && start <= end && end < 64 && low < 14,
        };
        possible.then_some(Scan { components, band, high, low })
    }
}

/// The segment at `pos` (after its marker): its contents and what comes after it.
fn segment(bytes: &[u8], pos: usize) -> Option<(&[u8], usize)> {
    let length = u16::from_be_bytes(*bytes.get(pos..)?.first_chunk()?) as usize;
    Some((bytes.get(pos + 2..pos + length)?, pos + length))
}

/// Markers that have no segment (restarts, a start of image, TEM), and codes no marker has.
fn stands_alone(code: u8) -> bool {
    matches!(code, 0x01..=0xBF | 0xD0..=0xD8)
}

/// A JPEG file's bytes decoded to 1/1, 1/2, 1/4 or 1/8 of its size (rounded up) by its inverse DCTs, then to 1/`n`
/// of that (rounded up again) by averaging: (that scale, `n`) as `scale` says of its width and height. Averaged as
/// its rows are made (as [`scale_down`](super::super::scale_down) makes them from the whole picture, to the bit): the
/// whole picture's pixels never held where `n` is above 1.
pub(super) fn decode_jpeg(bytes: &[u8], scale: impl FnOnce(i32, i32) -> (usize, usize)) -> Option<RgbaImage> {
    if !bytes.starts_with(&[0xFF, 0xD8]) {
        return None;
    }
    let mut tables = Tables::default();
    let mut header: Option<Header> = None;
    let mut pos = 2;
    // Up to the first scan.
    let (frame, scan, then) = loop {
        let code;
        (pos, code) = find_marker(bytes, pos)?;
        if stands_alone(code) {
            continue;
        }
        let body;
        (body, pos) = segment(bytes, pos)?;
        match code {
            0xC0..=0xC2 if header.is_none() => header = Some(Header::parse(code, body)?),
            // Another frame, or one of a kind not decoded (lossless, hierarchical, arithmetic coding).
            0xC0..=0xC3 | 0xC5..=0xC7 | 0xC9..=0xCF => return None,
            0xD9 => return None,
            0xDA => {
                let header = header?;
                let (scale, then) = scale(header.width as i32, header.height as i32);
                let scale = match scale {
                    8.. => 8,
                    4.. => 4,
                    2.. => 2,
                    _ => 1,
                };
                let frame = header.frame(scale, tables.adobe);
                let scan = Scan::parse(body, &frame)?;
                break (frame, scan, then.max(1));
            }
            _ => tables.read(code, body)?,
        }
    };
    let (width, height) = (frame.out_width, frame.out_height);
    if then > 1 {
        let mut out = Output::Shrunk(then, Vec::new());
        Decoder { bytes, pos, frame, tables }.decode(scan, &mut out)?;
        let Output::Shrunk(_, parts) = out else { return None };
        return Shrink::join(parts);
    }
    let mut rgba = vec![0u8; width * height * 4];
    Decoder { bytes, pos, frame, tables }.decode(scan, &mut Output::Pixels(&mut rgba))?;
    Some(RgbaImage { width: width as i32, height: height as i32, rgba })
}

/// What the pixels made go into.
enum Output<'o> {
    /// The picture's rows, all of them.
    Pixels(&'o mut [u8]),
    /// A picture 1/`.0` the size, each row summed into it as it comes: the parts the threads' bands made of it.
    Shrunk(usize, Vec<Shrink>),
}

impl Output<'_> {
    /// All the rows written by one `write`.
    fn all(&mut self, frame: &Frame, write: impl FnOnce(&mut BandRows)) -> Option<()> {
        match self {
            Output::Pixels(out) => write(&mut BandRows::Pixels(out, 0)),
            Output::Shrunk(sample, parts) => {
                let (w, h) = (frame.out_width, frame.out_height);
                let mut rows = BandRows::Shrunk(Shrink::part(w, h, *sample, 0..h)?, Vec::new());
                write(&mut rows);
                if let BandRows::Shrunk(part, _) = rows {
                    parts.push(part);
                }
            }
        }
        Some(())
    }
}

/// Where a band's rows of pixels go: into the picture's (its part of them, from its row `.1` on), or summed into a
/// smaller one as they come (made in `.1` first, a few at a time).
enum BandRows<'o> {
    Pixels(&'o mut [u8], usize),
    Shrunk(Shrink, Vec<u8>),
}

/// How many rows of pixels are made at a time where they are summed into a smaller picture.
const SHRUNK_ROWS: usize = 16;

impl BandRows<'_> {
    /// Rows `rows` of pixels made of `samples`.
    fn write(&mut self, frame: &Frame, samples: &[Samples; 4], rows: Range<usize>, scratch: &mut Scratch) {
        let width = frame.out_width * 4;
        match self {
            BandRows::Pixels(out, first) => {
                let part = &mut out[(rows.start - *first) * width..(rows.end - *first) * width];
                rows::write(frame, samples, rows.start, part, scratch);
            }
            BandRows::Shrunk(shrink, room) => {
                for start in rows.clone().step_by(SHRUNK_ROWS) {
                    let end = (start + SHRUNK_ROWS).min(rows.end);
                    room.resize((end - start) * width, 0);
                    rows::write(frame, samples, start, room, scratch);
                    room.chunks_exact(width).for_each(|row| shrink.row(row));
                }
            }
        }
    }

    /// Rows `rows` gray: where the data ended.
    fn gray(&mut self, frame: &Frame, rows: Range<usize>) {
        let width = frame.out_width * 4;
        match self {
            BandRows::Pixels(out, first) => {
                out[(rows.start - *first) * width..(rows.end - *first) * width].as_chunks_mut::<4>().0.fill(GRAY);
            }
            BandRows::Shrunk(shrink, room) => {
                room.resize(width, 0);
                room.as_chunks_mut::<4>().0.fill(GRAY);
                rows.for_each(|_| shrink.row(room));
            }
        }
    }
}

struct Decoder<'a> {
    bytes: &'a [u8],
    /// Where the scan's data starts.
    pos: usize,
    frame: Frame,
    tables: Tables,
}

impl Decoder<'_> {
    fn decode(mut self, scan: Scan, out: &mut Output) -> Option<()> {
        if self.frame.progressive {
            self.progressive(scan, out)
        } else if scan.components.len() == self.frame.components.len() {
            self.start(&scan)?;
            self.sequential(&scan, out)
        } else {
            self.by_component(scan, out)
        }
    }

    /// A scan starts: its components' quantization tables are those there are now, if they have none yet.
    fn start(&mut self, scan: &Scan) -> Option<()> {
        for &(i, ..) in &scan.components {
            let component = &mut self.frame.components[i];
            if component.quantization.is_none() {
                component.quantization = Some(self.tables.quantization[component.table]?);
            }
        }
        Some(())
    }

    /// The next scan after `pos`, the tables before it read; none at the end (or at what makes no sense).
    fn next_scan(&mut self, mut pos: usize) -> Option<Scan> {
        loop {
            let code;
            (pos, code) = find_marker(self.bytes, pos)?;
            if stands_alone(code) {
                continue;
            }
            if code == 0xD9 {
                return None;
            }
            let body;
            (body, pos) = segment(self.bytes, pos)?;
            if code == 0xDA {
                self.pos = pos;
                return Scan::parse(body, &self.frame);
            }
            self.tables.read(code, body)?;
        }
    }

    /// Every component in one scan: pixels made as it is read, a row of units at a time.
    fn sequential(&self, scan: &Scan, out: &mut Output) -> Option<()> {
        let frame = &self.frame;
        let start = Entropy::new(self, scan)?;
        // Threads each start where a row of units starts after a restart marker.
        let interval = start.interval;
        let threads = threads(frame);
        if threads > 1 && interval > 0 {
            let aligned = (1..=frame.units_y).find(|rows| (rows * frame.units_x).is_multiple_of(interval));
            let aligned = aligned.unwrap_or(frame.units_y);
            let intervals = (frame.units_x * frame.units_y).div_ceil(interval);
            let bands = bands(frame, threads, aligned, aligned);
            if bands.len() > 1
                && let Some(restarts) = restarts(self.bytes, self.pos, intervals - 1)
            {
                return in_bands(frame, bands, threads, out, |band| {
                    let from = band.from;
                    let mut entropy = start.clone();
                    entropy.units -= from * frame.units_x;
                    if from > 0 {
                        entropy.bits = Bits::new(self.bytes, restarts[from * frame.units_x / interval - 1]);
                    }
                    move |row, buffers: &mut [Vec<u8>; 4]| entropy.units(frame, row, frame.units_x, buffers, (row, 1))
                });
            }
        }
        let whole = vec![Band { from: 0, rows: 0..frame.units_y }];
        in_bands(frame, whole, 1, out, |_| {
            let mut entropy = start.clone();
            move |row, buffers: &mut [Vec<u8>; 4]| entropy.units(frame, row, frame.units_x, buffers, (row, 1))
        })
    }

    /// Components in scans of their own (or a few together): all of them decoded, then made pixels.
    fn by_component(mut self, mut scan: Scan, out: &mut Output) -> Option<()> {
        let size = |c: &Component| c.stride * c.unit_rows * self.frame.units_y;
        let mut planes: [Vec<u8>; 4] = Default::default();
        for (plane, component) in planes.iter_mut().zip(&self.frame.components) {
            *plane = vec![128; size(component)];
        }
        for n in 0..MAX_SCANS {
            let usable = self.start(&scan);
            let entropy = usable.and_then(|_| Entropy::new(&self, &scan));
            let Some(mut entropy) = entropy else {
                if n == 0 {
                    return None;
                }
                break;
            };
            let (units_x, units_y) = match scan.components[..] {
                [(only, ..)] => (self.frame.components[only].blocks_x, self.frame.components[only].blocks_y),
                _ => (self.frame.units_x, self.frame.units_y),
            };
            for row in 0..units_y {
                if entropy.units(&self.frame, row, units_x, &mut planes, (0, 0)) {
                    break;
                }
            }
            let pos = entropy.bits.position();
            match self.next_scan(pos) {
                Some(next) => scan = next,
                None => break,
            }
        }
        let samples = std::array::from_fn(|i| Samples { data: &planes[i], first: 0, lead: 0 });
        let frame = &self.frame;
        out.all(frame, |rows| rows.write(frame, &samples, 0..frame.out_height, &mut Scratch::default()))
    }

    fn progressive(mut self, mut scan: Scan, out: &mut Output) -> Option<()> {
        let needed = self.needed_scans(&scan);
        let mut blocks = Coefficients::new(&self.frame, &needed);
        for n in 0..MAX_SCANS {
            let mut pos = self.pos;
            if self.start(&scan).is_none() {
                break;
            }
            if needed.scans.get(n).copied().unwrap_or(true) {
                let Some(end) = self.progressive_scan(&scan, &mut blocks) else { break };
                pos = end;
            }
            match self.next_scan(pos) {
                Some(next) => scan = next,
                None => break,
            }
        }
        let frame = &self.frame;
        if frame.components.iter().all(|c| c.quantization.is_none()) {
            return None;
        }
        let threads = threads(frame);
        let bands = bands(frame, if threads > 1 { frame.units_y.div_ceil(PROGRESSIVE_BAND) } else { 1 }, 1, 1);
        // The coefficients are freed part by part, each after its last use: the pixels take their place.
        let Coefficients { parts, part_rows, row_size, starts, .. } = blocks;
        let mut uses = vec![0; parts.len()];
        bands.iter().flat_map(|band| band.from..band.rows.end).for_each(|row| uses[row / part_rows] += 1);
        let part = |(values, uses)| (RwLock::new(values), AtomicUsize::new(uses));
        let parts: Vec<(RwLock<Vec<i16>>, AtomicUsize)> = parts.into_iter().zip(uses).map(part).collect();
        in_bands(frame, bands, threads, out, |_| {
            |row, buffers: &mut [Vec<u8>; 4]| {
                let (values, uses) = &parts[row / part_rows];
                if let Ok(values) = values.read() {
                    let values = &values[row % part_rows * row_size..];
                    for ((component, &start), buffer) in frame.components.iter().zip(&starts).zip(buffers) {
                        samples(frame, component, &values[start..], buffer);
                    }
                }
                if uses.fetch_sub(1, Ordering::AcqRel) == 1
                    && let Ok(mut values) = values.write()
                {
                    *values = Vec::new();
                }
                false
            }
        })
    }

    /// Which scans a progressive file's scaled-down decode needs, from this one on: those of the coefficients it
    /// uses, and those that say which others aren't zero where a later scan it needs goes over them.
    fn needed_scans(&self, first: &Scan) -> Needed {
        let components = &self.frame.components;
        let mut needed = Needed { scans: Vec::new(), history: [false; 4] };
        if components.iter().all(|c| c.coefficients == 64) {
            return needed;
        }
        let of = |scan: &Scan| (scan.components[0].0, scan.band, scan.high);
        let mut scans = vec![of(first)];
        let mut pos = self.pos;
        while scans.len() < MAX_SCANS
            && let Some((after, code)) = find_marker(self.bytes, pos)
        {
            pos = after;
            if stands_alone(code) {
                continue;
            }
            let Some((body, after)) = segment(self.bytes, pos).filter(|_| code != 0xD9) else { break };
            pos = after;
            if code == 0xDA {
                let Some(scan) = Scan::parse(body, &self.frame) else { break };
                scans.push(of(&scan));
            }
        }
        let mut used: Vec<u64> = components.iter().map(|c| u64::MAX >> (64 - c.coefficients)).collect();
        for &(i, (start, end), high) in scans.iter().rev() {
            let band = (u64::MAX << start) & (u64::MAX >> (63 - end));
            let need = start == 0 || used[i] & band != 0;
            needed.scans.push(need);
            if need && start > 0 && high > 0 {
                used[i] |= band;
                needed.history[i] = components[i].coefficients < 64;
            }
        }
        needed.scans.reverse();
        needed
    }

    /// One scan of a progressive file: where its data ended, or none where a bad code did.
    fn progressive_scan(&self, scan: &Scan, blocks: &mut Coefficients) -> Option<usize> {
        let mut entropy = Entropy::new(self, scan)?;
        let refining = scan.high > 0;
        // (A component alone: its own rows of blocks, of which a row of units may have more than one.)
        let (units_x, units_y, lines) = match scan.components[..] {
            [(only, ..)] => {
                let component = &self.frame.components[only];
                (component.blocks_x, component.blocks_y, component.v)
            }
            _ => (self.frame.units_x, self.frame.units_y, 1),
        };
        let mut run = 0;
        for y in 0..units_y {
            let row = y / lines;
            let part = &mut blocks.parts[row / blocks.part_rows];
            let row = &mut part[row % blocks.part_rows * blocks.row_size..][..blocks.row_size];
            for x in 0..units_x {
                if scan.band.0 == 0 {
                    for part in &mut entropy.parts {
                        let component = &self.frame.components[part.component];
                        let across = self.frame.units_x * component.h;
                        for v in 0..part.v {
                            for h in 0..part.h {
                                let block = (y % lines + v) * across + x * part.h + h;
                                let value = &mut row[blocks.starts[part.component] + block * component.coefficients];
                                if refining {
                                    *value |= (entropy.bits.bit() as i16) << scan.low;
                                } else {
                                    part.prediction = part.prediction.wrapping_add(entropy.bits.dc(&part.dc)?);
                                    *value = (part.prediction << scan.low) as i16;
                                }
                            }
                        }
                    }
                } else if run > 0 && !refining {
                    run -= 1;
                } else {
                    let part = &entropy.parts[0];
                    let component = &self.frame.components[part.component];
                    let across = self.frame.units_x * component.h;
                    let at = blocks.starts[part.component] + (y % lines * across + x) * component.coefficients;
                    let values = &mut row[at..at + component.coefficients];
                    let mut history = blocks.nonzero[part.component].get_mut(y * across + x);
                    if refining {
                        let mut nonzero = history.as_ref().map_or_else(|| nonzero(values), |h| **h);
                        entropy.bits.ac_refine(&part.ac, scan.band, scan.low, values, &mut nonzero, &mut run)?;
                        if let Some(history) = history {
                            *history = nonzero;
                        }
                    } else {
                        let more;
                        let found;
                        (found, more) = entropy.bits.ac_first(&part.ac, scan.band, scan.low, values)?;
                        run = more;
                        if let Some(history) = &mut history {
                            **history |= found;
                        }
                    }
                }
                if entropy.after_unit() {
                    run = 0;
                }
                if entropy.ended {
                    return Some(entropy.bits.position());
                }
            }
        }
        Some(entropy.bits.position())
    }
}

struct Needed {
    /// By their order (others: needed).
    scans: Vec<bool>,
    /// The components a later scan goes over coefficients of that aren't kept.
    history: [bool; 4],
}

/// A progressive picture's coefficients.
struct Coefficients {
    /// `part_rows` rows of units each, of `row_size` coefficients. In a row of units each component's are from `starts`
    /// on: its blocks, row by row, as many coefficients of each as it needs, from the first in zigzag order.
    parts: Vec<Vec<i16>>,
    part_rows: usize,
    row_size: usize,
    starts: Vec<usize>,
    /// Which of each block's 64 aren't zero, for the components where that can't be told from the values and is needed.
    nonzero: [Vec<u64>; 4],
}

impl Coefficients {
    fn new(frame: &Frame, needed: &Needed) -> Coefficients {
        let mut starts = Vec::new();
        let mut nonzero: [Vec<u64>; 4] = Default::default();
        let mut row_size = 0;
        for (i, component) in frame.components.iter().enumerate() {
            let count = frame.units_x * component.h * component.v;
            starts.push(row_size);
            row_size += count * component.coefficients;
            if needed.history[i] {
                nonzero[i] = vec![0; count * frame.units_y];
            }
        }
        // A row of units each, or if they are many, parts big enough for every allocator to give them back to the
        // system as soon as they are freed (glibc's: more than 32 MiB).
        let big = (33 << 19) / row_size + 1;
        let part_rows = if frame.units_y > big * 2 { big } else { 1 };
        let mut parts = Vec::new();
        for first in (0..frame.units_y).step_by(part_rows) {
            parts.push(vec![0; part_rows.min(frame.units_y - first) * row_size]);
        }
        Coefficients { parts, part_rows, row_size, starts, nonzero }
    }
}

/// A component's coefficients in a row of units made samples, after the buffer's first row.
fn samples(frame: &Frame, component: &Component, values: &[i16], buffer: &mut [u8]) {
    let Some(quantization) = &component.quantization else { return };
    let across = frame.units_x * component.h;
    for (i, values) in values.chunks_exact(component.coefficients).take(across * component.v).enumerate() {
        let mut block = [0i16; 64];
        let mut left = nonzero(values);
        let end = 64 - left.leading_zeros() as usize;
        while left != 0 {
            let k = left.trailing_zeros() as usize;
            let value = values[k] as i32 * quantization[k & 63] as i32;
            block[ZIGZAG[k & 63] as usize & 63] = value.clamp(i16::MIN as i32, i16::MAX as i32) as i16;
            left &= left - 1;
        }
        let at = (i / across * component.ny + 1) * component.stride + i % across * component.nx;
        dct::inverse(&block, end, component.nx, component.ny, &mut buffer[at..], component.stride);
    }
}

/// Which of a block's values aren't zero.
fn nonzero(values: &[i16]) -> u64 {
    let mut found = 0;
    for (i, part) in values.chunks(8).enumerate() {
        let bits = part.iter().enumerate().fold(0u8, |bits, (j, &v)| bits | ((v != 0) as u8) << j);
        found |= (bits as u64) << (i * 8);
    }
    found
}

/// A scan's component: its blocks in a unit, its tables, its last DC coefficient.
#[derive(Clone)]
struct Part {
    component: usize,
    h: usize,
    v: usize,
    dc: Arc<Huffman>,
    ac: Arc<Huffman>,
    prediction: i32,
}

/// A scan's data being read.
#[derive(Clone)]
struct Entropy<'a> {
    bits: Bits<'a>,
    parts: Vec<Part>,
    /// Units between restart markers (0: none), and left until the next.
    interval: usize,
    left: usize,
    /// Units still to read.
    units: usize,
    /// Not since a bad code (until the next restart marker).
    good: bool,
    /// No more data.
    ended: bool,
}

impl<'a> Entropy<'a> {
    fn new(decoder: &Decoder<'a>, scan: &Scan) -> Option<Entropy<'a>> {
        let mut parts = Vec::new();
        for &(component, dc, ac) in &scan.components {
            let Component { h, v, .. } = decoder.frame.components[component];
            let (h, v) = if scan.components.len() == 1 { (1, 1) } else { (h, v) };
            let progressive = decoder.frame.progressive;
            // (A progressive scan has codes of one kind only, or none: its other tables may not be there.)
            let dc_table = decoder.tables.huffman(false, dc);
            let ac_table = decoder.tables.huffman(true, ac);
            let (dc, ac) = match (dc_table, ac_table) {
                (Some(dc), Some(ac)) => (dc, ac),
                (Some(dc), None) if progressive && scan.band.0 == 0 => (dc.clone(), dc),
                (None, Some(ac)) if progressive && scan.band.0 > 0 => (ac.clone(), ac),
                _ => return None,
            };
            parts.push(Part { component, h, v, dc, ac, prediction: 0 });
        }
        let units = match scan.components[..] {
            [(only, ..)] => decoder.frame.components[only].blocks_x * decoder.frame.components[only].blocks_y,
            _ => decoder.frame.units_x * decoder.frame.units_y,
        };
        let interval = decoder.tables.restart_interval;
        let bits = Bits::new(decoder.bytes, decoder.pos);
        Some(Entropy { bits, parts, interval, left: interval, units, good: true, ended: false })
    }

    /// A unit was read: on to the next restart marker's data if it is time (true then).
    fn after_unit(&mut self) -> bool {
        self.units -= 1;
        if self.good && self.bits.overran() && !(self.interval > 0 && self.bits.before_restart()) {
            (self.good, self.ended) = (false, true);
        }
        if self.interval == 0 || self.units == 0 || self.ended {
            return false;
        }
        self.left -= 1;
        if self.left > 0 {
            return false;
        }
        self.left = self.interval;
        self.good = self.bits.restart();
        self.ended = !self.good;
        self.parts.iter_mut().for_each(|p| p.prediction = 0);
        true
    }

    /// A sequential scan's row of units decoded into each component's buffer, whose row `place.1` is the first of
    /// the units' row `place.0`. Whether the data has ended.
    fn units(
        &mut self,
        frame: &Frame,
        row: usize,
        units_x: usize,
        buffers: &mut [Vec<u8>; 4],
        place: (usize, usize),
    ) -> bool {
        for x in 0..units_x {
            for part in &mut self.parts {
                let component = &frame.components[part.component];
                let quantization = component.quantization.as_ref().unwrap_or(&[1; 64]);
                let buffer = &mut buffers[part.component];
                for v in 0..part.v {
                    let y = ((row - place.0) * part.v + v) * component.ny + place.1;
                    for h in 0..part.h {
                        let at = y * component.stride + (x * part.h + h) * component.nx;
                        let mut block = [0i16; 64];
                        let mut end = 1;
                        if self.good {
                            let last = component.coefficients - 1;
                            let prediction = &mut part.prediction;
                            match self.bits.block((&part.dc, &part.ac), quantization, last, prediction, &mut block) {
                                Some(e) => end = e,
                                None => {
                                    block = [0; 64];
                                    self.good = false;
                                    self.ended = self.interval == 0;
                                }
                            }
                        }
                        dct::inverse(&block, end, component.nx, component.ny, &mut buffer[at..], component.stride);
                    }
                }
            }
            self.after_unit();
        }
        self.ended
    }
}

/// Where the data after each restart marker starts, if there are as many as there should be, in order.
fn restarts(bytes: &[u8], mut pos: usize, count: usize) -> Option<Vec<usize>> {
    let mut found = Vec::new();
    loop {
        let code;
        (pos, code) = find_marker(bytes, pos)?;
        if code != 0xD0 + (found.len() % 8) as u8 {
            return (found.len() == count && !(0xD0..=0xD7).contains(&code)).then_some(found);
        }
        found.push(pos);
    }
}

/// How many threads a picture's decode may use: its bands are shared out evenly, so it ends with the slowest
/// thread's, and only fast cores are counted ([`kompoz_cpus::fast_cores`]).
fn threads(frame: &Frame) -> usize {
    let pixels = frame.units_x * frame.units_y * 64 * frame.components.iter().map(|c| c.h * c.v).max().unwrap_or(1);
    if pixels < THREADED_PIXELS || cfg!(target_family = "wasm") {
        return 1;
    }
    kompoz_cpus::fast_cores().min(MAX_THREADS)
}

/// Rows of units one thread makes the pixels of, decoding from the row `from` on (before them where their first
/// pixels need the samples above).
struct Band {
    from: usize,
    rows: Range<usize>,
}

/// The picture in `count` parts, each a multiple of `aligned` rows of units, `before` more
/// decoded first where that is needed.
fn bands(frame: &Frame, count: usize, aligned: usize, before: usize) -> Vec<Band> {
    let before = if frame.waiting() > 0 { before } else { 0 };
    let mut each = frame.units_y.div_ceil(count).next_multiple_of(aligned);
    if before * 4 > each {
        each = frame.units_y; // (too much of it would be decoded twice)
    }
    let starts = (0..frame.units_y).step_by(each.max(1));
    starts
        .map(|start| Band { from: start.saturating_sub(before), rows: start..(start + each).min(frame.units_y) })
        .collect()
}

/// The first row of pixels a band makes, and the row after its last.
fn band_pixels(frame: &Frame, band: &Band) -> Range<usize> {
    let waiting = frame.waiting();
    let first = if band.rows.start == 0 { 0 } else { band.rows.start * frame.unit_height - waiting };
    let end =
        if band.rows.end == frame.units_y { frame.out_height } else { band.rows.end * frame.unit_height - waiting };
    first..end
}

/// Every band's pixels written, by so many threads in turn: `reader` gives what decodes a band's rows. None where a
/// smaller picture's parts can't be had.
fn in_bands<F>(
    frame: &Frame,
    bands: Vec<Band>,
    threads: usize,
    out: &mut Output,
    reader: impl Fn(&Band) -> F + Sync,
) -> Option<()>
where
    F: FnMut(usize, &mut [Vec<u8>; 4]) -> bool,
{
    let threads = threads.min(bands.len());
    let mut parts = Vec::new();
    match out {
        Output::Pixels(out) => {
            let mut out: &mut [u8] = out;
            for band in bands {
                let rows = band_pixels(frame, &band);
                let part;
                (part, out) = std::mem::take(&mut out).split_at_mut(rows.len() * frame.out_width * 4);
                parts.push((band, BandRows::Pixels(part, rows.start)));
            }
        }
        Output::Shrunk(sample, _) => {
            for band in bands {
                let rows = band_pixels(frame, &band);
                let part = Shrink::part(frame.out_width, frame.out_height, *sample, rows)?;
                parts.push((band, BandRows::Shrunk(part, Vec::new())));
            }
        }
    }
    let count = parts.len();
    let parts = Mutex::new(parts.into_iter().enumerate());
    let next = || parts.lock().unwrap_or_else(|e| e.into_inner()).next();
    let done = Mutex::new(Vec::new());
    let work = || {
        while let Some((i, (band, mut rows))) = next() {
            write_band(frame, &band, &mut rows, reader(&band));
            if let BandRows::Shrunk(part, _) = rows {
                done.lock().unwrap_or_else(|e| e.into_inner()).push((i, part));
            }
        }
    };
    std::thread::scope(|scope| {
        for _ in 1..threads {
            // (Where no more threads can be had, the others do it.)
            let _ = std::thread::Builder::new().spawn_scoped(scope, work);
        }
        work();
    });
    if let Output::Shrunk(_, parts) = out {
        let mut done = done.into_inner().unwrap_or_else(|e| e.into_inner());
        if done.len() != count {
            return None;
        }
        done.sort_by_key(|(i, _)| *i);
        parts.extend(done.into_iter().map(|(_, part)| part));
    }
    Some(())
}

/// A band's pixels written: `read` decodes a row of units into each component's buffer (after its first row, which
/// is the last one before them) and says if the data has ended: gray from there on.
fn write_band(frame: &Frame, band: &Band, out: &mut BandRows, mut read: impl FnMut(usize, &mut [Vec<u8>; 4]) -> bool) {
    let mut buffers: [Vec<u8>; 4] = Default::default();
    for (buffer, component) in buffers.iter_mut().zip(&frame.components) {
        *buffer = vec![128; component.stride * (component.unit_rows + 1)];
    }
    let mut scratch = Scratch::default();
    let waiting = frame.waiting();
    let pixels = band_pixels(frame, band);
    let mut done = pixels.start;
    for row in band.from..band.rows.end {
        let ended = read(row, &mut buffers);
        if row >= band.rows.start {
            let ready = (row + 1) * frame.unit_height - if row + 1 == frame.units_y { 0 } else { waiting };
            let end = ready.min(pixels.end).max(done);
            let samples = std::array::from_fn(|i| match frame.components.get(i) {
                Some(component) => Samples { data: &buffers[i], first: row * component.unit_rows, lead: 1 },
                None => Samples::default(),
            });
            out.write(frame, &samples, done..end, &mut scratch);
            done = end;
        }
        if ended {
            break;
        }
        for (buffer, component) in buffers.iter_mut().zip(&frame.components) {
            buffer.copy_within(component.stride * component.unit_rows.., 0);
        }
    }
    out.gray(frame, done..pixels.end);
}
