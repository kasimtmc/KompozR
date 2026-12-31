//! The zstd decoder (RFC 8878 §3): frames one after the other (skippable ones passed over), each one's blocks
//! (raw, RLE, compressed: literals and sequences) decoded into a window of what was decoded before, its content size
//! and checksum checked where it has them. Read as a stream: what a block decodes is given out before the next one
//! is read, the window kept behind it, so memory is the window's size (at most its limit) and a block's.

use std::io::{self, Read};

use super::bits::BackwardBits;
use super::fse::{self, DecodeTable};
use super::huff::{self, HuffTable};
use super::xxhash::Xxh64;
use super::{
    LL_BASE, LL_BITS, LL_DEFAULT, MAGIC, MAX_BLOCK, ML_BASE, ML_BITS, ML_DEFAULT, OF_DEFAULT, SKIPPABLE_MAGIC,
    SKIPPABLE_MASK,
};
use crate::Error;

/// The window's default limit: zstd's own (`--memory=128MB`); a frame asking for more is refused.
pub const DEFAULT_WINDOW_LIMIT: u64 = 128 << 20;

/// A zstd stream decoded as it is read: `R`'s frames, one after the other (a damaged one an error of kind
/// `InvalidData` holding the [`Error`]: [`crate::from_io`] gives it back).
pub struct ZstdDecoder<R: Read> {
    input: R,
    window_limit: u64,
    out: Vec<u8>,
    /// What of `out` was given out.
    given: usize,
    frame: Option<Frame>,
    /// No frame after the last one.
    ended: bool,
    /// Whether a frame was read at all (an empty input isn't a zstd stream).
    any: bool,
}

/// A frame being decoded.
struct Frame {
    window: u64,
    content_size: Option<u64>,
    checksum: Option<Xxh64>,
    decoded: u64,
    last_block: bool,
    repeats: [u64; 3],
    huffman: Option<HuffTable>,
    tables: [Option<DecodeTable>; 3],
}

fn damaged(why: impl Into<String>) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, Error::Malformed(format!("zstd: {}", why.into())))
}

impl<R: Read> ZstdDecoder<R> {
    /// The decoder of `input`, the window limited to [`DEFAULT_WINDOW_LIMIT`].
    pub fn new(input: R) -> ZstdDecoder<R> {
        ZstdDecoder {
            input,
            window_limit: DEFAULT_WINDOW_LIMIT,
            out: Vec::new(),
            given: 0,
            frame: None,
            ended: false,
            any: false,
        }
    }

    /// The largest window a frame may ask for (what decoding it holds in memory).
    pub fn window_limit(mut self, bytes: u64) -> ZstdDecoder<R> {
        self.window_limit = bytes;
        self
    }

    /// The stream it reads.
    pub fn into_inner(self) -> R {
        self.input
    }

    /// Fills `buf` exactly; `Ok(false)` where the input ended before its first byte.
    fn read_full(&mut self, buf: &mut [u8]) -> io::Result<bool> {
        let mut at = 0;
        while at < buf.len() {
            match self.input.read(&mut buf[at..]) {
                Ok(0) if at == 0 => return Ok(false),
                Ok(0) => return Err(damaged("cut short")),
                Ok(n) => at += n,
                Err(e) if e.kind() == io::ErrorKind::Interrupted => {}
                Err(e) => return Err(e),
            }
        }
        Ok(true)
    }

    fn need(&mut self, buf: &mut [u8]) -> io::Result<()> {
        if self.read_full(buf)? { Ok(()) } else { Err(damaged("cut short")) }
    }

    /// The next frame's header read (skippable frames passed over); `false` at the stream's end.
    fn start_frame(&mut self) -> io::Result<bool> {
        loop {
            let mut magic = [0u8; 4];
            if !self.read_full(&mut magic)? {
                if !self.any {
                    return Err(damaged("an empty stream"));
                }
                return Ok(false);
            }
            let magic = u32::from_le_bytes(magic);
            if magic & SKIPPABLE_MASK == SKIPPABLE_MAGIC {
                let mut size = [0u8; 4];
                self.need(&mut size)?;
                let size = u64::from(u32::from_le_bytes(size));
                let skipped = io::copy(&mut (&mut self.input).take(size), &mut io::sink())?;
                if skipped != size {
                    return Err(damaged("a skippable frame cut short"));
                }
                self.any = true;
                continue;
            }
            if magic != MAGIC {
                return Err(damaged(if self.any { "data after the last frame" } else { "not a zstd stream" }));
            }
            self.any = true;
            let mut descriptor = [0u8; 1];
            self.need(&mut descriptor)?;
            let d = descriptor[0];
            let fcs_flag = d >> 6;
            let single = d & 0x20 != 0;
            if d & 0x08 != 0 {
                return Err(damaged("a reserved bit of the frame header set"));
            }
            let checksum = d & 0x04 != 0;
            let dictionary_bytes = [0, 1, 2, 4][usize::from(d & 3)];
            let mut window = 0u64;
            if !single {
                let mut w = [0u8; 1];
                self.need(&mut w)?;
                let log = 10 + u64::from(w[0] >> 3);
                let base = 1u64 << log;
                window = base + (base / 8) * u64::from(w[0] & 7);
            }
            let mut dictionary = [0u8; 4];
            self.need(&mut dictionary[..dictionary_bytes])?;
            if u32::from_le_bytes(dictionary) != 0 {
                return Err(io::Error::new(
                    io::ErrorKind::InvalidData,
                    Error::Unsupported("zstd: a frame made with a dictionary".into()),
                ));
            }
            let fcs_bytes = match (fcs_flag, single) {
                (0, false) => 0,
                (0, true) => 1,
                (1, _) => 2,
                (2, _) => 4,
                _ => 8,
            };
            let mut fcs = [0u8; 8];
            self.need(&mut fcs[..fcs_bytes])?;
            let content_size = match fcs_bytes {
                0 => None,
                2 => Some(u64::from(u16::from_le_bytes([fcs[0], fcs[1]])) + 256),
                _ => Some(u64::from_le_bytes(fcs)),
            };
            if single {
                window = content_size.unwrap_or(0);
            }
            if window > self.window_limit {
                return Err(io::Error::new(
                    io::ErrorKind::InvalidData,
                    Error::TooLarge(format!(
                        "zstd: a frame's window of {window} bytes, over the limit of {}",
                        self.window_limit
                    )),
                ));
            }
            self.frame = Some(Frame {
                window,
                content_size,
                checksum: checksum.then(Xxh64::new),
                decoded: 0,
                last_block: false,
                repeats: [1, 4, 8],
                huffman: None,
                tables: [None, None, None],
            });
            return Ok(true);
        }
    }

    /// The frame's end: its checksum and content size checked.
    fn end_frame(&mut self) -> io::Result<()> {
        let frame = self.frame.take().expect("a frame");
        if let Some(size) = frame.content_size
            && size != frame.decoded
        {
            return Err(damaged(format!("{} bytes decoded, not the frame's {size}", frame.decoded)));
        }
        if let Some(hash) = frame.checksum {
            let mut stored = [0u8; 4];
            self.need(&mut stored)?;
            if u32::from_le_bytes(stored) != hash.finish() as u32 {
                return Err(damaged("the content checksum is wrong"));
            }
        }
        Ok(())
    }

    /// The next block decoded onto `out`.
    fn block(&mut self) -> io::Result<()> {
        let mut header = [0u8; 3];
        self.need(&mut header)?;
        let header = u32::from(header[0]) | u32::from(header[1]) << 8 | u32::from(header[2]) << 16;
        let last = header & 1 != 0;
        let kind = (header >> 1) & 3;
        let size = (header >> 3) as usize;
        let frame = self.frame.as_mut().expect("a frame");
        frame.last_block = last;
        let max = frame.window.min(MAX_BLOCK as u64) as usize;
        let start = self.out.len();
        match kind {
            0 => {
                if size > max {
                    return Err(damaged("a block over its largest size"));
                }
                self.out.resize(start + size, 0);
                let mut at = start;
                while at < self.out.len() {
                    match self.input.read(&mut self.out[at..]) {
                        Ok(0) => return Err(damaged("cut short")),
                        Ok(n) => at += n,
                        Err(e) if e.kind() == io::ErrorKind::Interrupted => {}
                        Err(e) => return Err(e),
                    }
                }
            }
            1 => {
                if size > max {
                    return Err(damaged("a block over its largest size"));
                }
                let mut byte = [0u8; 1];
                self.need(&mut byte)?;
                self.out.resize(start + size, byte[0]);
            }
            2 => {
                if size > max {
                    return Err(damaged("a block over its largest size"));
                }
                let mut data = vec![0u8; size];
                self.need(&mut data)?;
                let frame = self.frame.as_mut().unwrap();
                compressed_block(frame, &data, &mut self.out, max).map_err(damaged)?;
            }
            _ => return Err(damaged("a reserved block type")),
        }
        let frame = self.frame.as_mut().unwrap();
        let made = (self.out.len() - start) as u64;
        frame.decoded += made;
        if let Some(size) = frame.content_size
            && frame.decoded > size
        {
            return Err(damaged("more decoded than the frame's content size"));
        }
        if let Some(hash) = &mut frame.checksum {
            hash.update(&self.out[start..]);
        }
        Ok(())
    }

    /// What was given out dropped, but for the window the next blocks may refer to.
    fn trim(&mut self) {
        let window = self.frame.as_ref().map_or(0, |f| f.window) as usize;
        let keep_from = self.out.len().saturating_sub(window).min(self.given);
        if keep_from >= (4 << 20).max(window) || (self.frame.is_none() && self.given == self.out.len()) {
            self.out.drain(..keep_from);
            self.given -= keep_from;
        }
    }
}

impl<R: Read> Read for ZstdDecoder<R> {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        while self.given == self.out.len() {
            if self.ended || buf.is_empty() {
                return Ok(0);
            }
            self.trim();
            match &self.frame {
                None => {
                    if !self.start_frame()? {
                        self.ended = true;
                        return Ok(0);
                    }
                }
                Some(frame) if frame.last_block => self.end_frame()?,
                Some(_) => self.block()?,
            }
        }
        let n = buf.len().min(self.out.len() - self.given);
        buf[..n].copy_from_slice(&self.out[self.given..self.given + n]);
        self.given += n;
        Ok(n)
    }
}

/// A compressed block's literals and sequences decoded onto `out`, at most `max` bytes.
fn compressed_block(frame: &mut Frame, data: &[u8], out: &mut Vec<u8>, max: usize) -> Result<(), String> {
    let mut literals = Vec::new();
    let took = read_literals(frame, data, &mut literals, max)?;
    let start = out.len();
    sequences(frame, &data[took..], &literals, out, start, max)?;
    if out.len() - start > max {
        return Err("a block decoding past its largest size".into());
    }
    Ok(())
}

/// The literals section read into `literals`: how many bytes it took.
fn read_literals(frame: &mut Frame, data: &[u8], literals: &mut Vec<u8>, max: usize) -> Result<usize, String> {
    let short = || "a literals section cut short".to_string();
    let b0 = *data.first().ok_or_else(short)?;
    let kind = b0 & 3;
    let format = (b0 >> 2) & 3;
    let byte = |i: usize| data.get(i).copied().map(usize::from).ok_or_else(short);
    if kind < 2 {
        let (regenerated, header) = match format {
            0 | 2 => (usize::from(b0 >> 3), 1),
            1 => (usize::from(b0 >> 4) + (byte(1)? << 4), 2),
            _ => (usize::from(b0 >> 4) + (byte(1)? << 4) + (byte(2)? << 12), 3),
        };
        if regenerated > max {
            return Err("literals over the block's largest size".into());
        }
        if kind == 0 {
            literals.extend_from_slice(data.get(header..header + regenerated).ok_or_else(short)?);
            return Ok(header + regenerated);
        }
        literals.resize(regenerated, *data.get(header).ok_or_else(short)?);
        return Ok(header + 1);
    }
    let (four, header, regenerated, compressed) = match format {
        0 | 1 => {
            let v = usize::from(b0) | byte(1)? << 8 | byte(2)? << 16;
            (format == 1, 3, (v >> 4) & 0x3FF, (v >> 14) & 0x3FF)
        }
        2 => {
            let v = usize::from(b0) | byte(1)? << 8 | byte(2)? << 16 | byte(3)? << 24;
            (true, 4, (v >> 4) & 0x3FFF, (v >> 18) & 0x3FFF)
        }
        _ => {
            // (40 bits: read as a u64, wider than a 32-bit target's usize — wasm32's; each size is 18 bits)
            let wide = |i: usize| data.get(i).copied().map(u64::from).ok_or_else(short);
            let v = u64::from(b0) | wide(1)? << 8 | wide(2)? << 16 | wide(3)? << 24 | wide(4)? << 32;
            (true, 5, ((v >> 4) & 0x3FFFF) as usize, ((v >> 22) & 0x3FFFF) as usize)
        }
    };
    if regenerated > max {
        return Err("literals over the block's largest size".into());
    }
    let mut body = data.get(header..header + compressed).ok_or_else(short)?;
    if kind == 2 {
        let (table, took) = huff::read_tree(body).ok_or("a damaged Huffman tree")?;
        frame.huffman = Some(table);
        body = &body[took..];
    }
    let table = frame.huffman.as_ref().ok_or("treeless literals without a Huffman tree before")?;
    literals.reserve(regenerated);
    table.decode(body, regenerated, four, literals).ok_or("damaged Huffman-coded literals")?;
    Ok(header + compressed)
}

/// The sequences section decoded and run: literals copied, matches copied from what was decoded before.
fn sequences(
    frame: &mut Frame,
    data: &[u8],
    literals: &[u8],
    out: &mut Vec<u8>,
    block_start: usize,
    max: usize,
) -> Result<(), String> {
    let short = || "a sequences section cut short".to_string();
    let b0 = usize::from(*data.first().ok_or_else(short)?);
    let byte = |i: usize| data.get(i).copied().map(usize::from).ok_or_else(short);
    let (count, mut at) = match b0 {
        0 => {
            out.extend_from_slice(literals);
            return if data.len() == 1 { Ok(()) } else { Err("data after a block's last sequence".into()) };
        }
        1..=127 => (b0, 1),
        128..=254 => (((b0 - 128) << 8) + byte(1)?, 2),
        _ => (byte(1)? + (byte(2)? << 8) + 0x7F00, 3),
    };
    let modes = byte(at)?;
    at += 1;
    if modes & 3 != 0 {
        return Err("reserved bits of the sequences' modes set".into());
    }
    // (literal lengths, offsets, match lengths: each one's table)
    let specs: [(usize, &[i16], u32, usize); 3] =
        [(modes >> 6, LL_DEFAULT, 9, 35), (modes >> 4 & 3, OF_DEFAULT, 8, 31), (modes >> 2 & 3, ML_DEFAULT, 9, 52)];
    for (i, (mode, default, max_log, max_symbol)) in specs.into_iter().enumerate() {
        let table = match mode {
            0 => DecodeTable::new(default, if i == 1 { 5 } else { 6 }).unwrap(),
            1 => {
                let symbol = byte(at)?;
                at += 1;
                if symbol > max_symbol {
                    return Err("an RLE symbol past its code's range".into());
                }
                DecodeTable::single(symbol as u8)
            }
            2 => {
                let (norm, log, took) =
                    fse::read_description(&data[at..], max_log, max_symbol).ok_or("a damaged FSE table")?;
                at += took;
                DecodeTable::new(&norm, log).ok_or("a damaged FSE table")?
            }
            _ => frame.tables[i].take().ok_or("a repeated FSE table without one before")?,
        };
        frame.tables[i] = Some(table);
    }
    let [Some(ll), Some(of), Some(ml)] = &frame.tables else { unreachable!() };
    let mut bits = BackwardBits::new(&data[at..]).ok_or("a damaged sequences bit stream")?;
    let mut states = [ll.log, of.log, ml.log].map(|log| bits.read(log) as usize);
    let mut used = 0usize;
    let window = frame.window;
    let before = frame.decoded;
    for n in 0..count {
        let (lls, ofs, mls) = (ll.states[states[0]], of.states[states[1]], ml.states[states[2]]);
        let of_code = u32::from(ofs.symbol);
        if of_code > 31 {
            return Err("an offset code past 31".into());
        }
        let of_value = (1u64 << of_code) + bits.read(of_code);
        let ml_code = usize::from(mls.symbol);
        let match_length = ML_BASE[ml_code] as usize + bits.read(ML_BITS[ml_code]) as usize;
        let ll_code = usize::from(lls.symbol);
        let literal_length = LL_BASE[ll_code] as usize + bits.read(LL_BITS[ll_code]) as usize;
        let repeats = &mut frame.repeats;
        let offset = if of_value > 3 {
            let offset = of_value - 3;
            *repeats = [offset, repeats[0], repeats[1]];
            offset
        } else {
            match of_value + u64::from(literal_length == 0) {
                1 => repeats[0],
                2 => {
                    *repeats = [repeats[1], repeats[0], repeats[2]];
                    repeats[0]
                }
                3 => {
                    *repeats = [repeats[2], repeats[0], repeats[1]];
                    repeats[0]
                }
                _ => {
                    let offset = repeats[0].wrapping_sub(1);
                    if offset == 0 {
                        return Err("a repeated offset of 0".into());
                    }
                    *repeats = [offset, repeats[0], repeats[1]];
                    offset
                }
            }
        };
        let lits = literals.get(used..used + literal_length).ok_or("a sequence past the block's literals")?;
        out.extend_from_slice(lits);
        used += literal_length;
        let decoded = before + (out.len() - block_start) as u64;
        if offset > decoded || offset > window.max(1) {
            return Err(format!("an offset of {offset} past what was decoded"));
        }
        if out.len() - block_start + match_length > max {
            return Err("a block decoding past its largest size".into());
        }
        let from = out.len() - offset as usize;
        if offset as usize >= match_length {
            out.extend_from_within(from..from + match_length);
        } else {
            for i in 0..match_length {
                let b = out[from + i];
                out.push(b);
            }
        }
        if n + 1 < count {
            let [s_ll, s_of, s_ml] = &mut states;
            *s_ll = usize::from(lls.base) + bits.read(u32::from(lls.bits)) as usize;
            *s_ml = usize::from(mls.base) + bits.read(u32::from(mls.bits)) as usize;
            *s_of = usize::from(ofs.base) + bits.read(u32::from(ofs.bits)) as usize;
        }
        if bits.overflowed() {
            return Err("the sequences bit stream read past its start".into());
        }
    }
    if bits.left() != 0 {
        return Err("bits left after the block's last sequence".into());
    }
    out.extend_from_slice(&literals[used..]);
    Ok(())
}

/// `data` (frames, one after the other) decoded: at most `limit` bytes ([`Error::TooLarge`] past it), the window
/// limited to [`DEFAULT_WINDOW_LIMIT`].
pub fn decompress(data: &[u8], limit: usize) -> Result<Vec<u8>, Error> {
    let mut out = Vec::new();
    let mut decoder = ZstdDecoder::new(data);
    let read = (&mut decoder).take(limit as u64 + 1).read_to_end(&mut out).map_err(crate::from_io)?;
    if read > limit {
        return Err(Error::TooLarge(format!("zstd: more than {limit} bytes decompressed")));
    }
    Ok(out)
}
