//! (feature `write`) The zstd encoder: one frame of 128 KiB blocks, written as its input comes (module docs).

use std::io::{self, Write};

use super::bits::BitWriter;
use super::fse::{self, EncodeTable};
use super::huff::HuffCode;
use super::xxhash::Xxh64;
use super::{LL_BASE, LL_BITS, LL_DEFAULT, MAGIC, MAX_BLOCK, ML_BASE, ML_BITS, ML_DEFAULT, OF_DEFAULT};

/// The shortest match looked for.
const MIN_MATCH: usize = 4;
/// The hash table's size (`1 << HASH_LOG` heads).
const HASH_LOG: u32 = 18;

/// What a level does: its window's log, how many candidates a position's chain is searched for, and whether the
/// next position is tried before a match is taken (lazy matching).
#[derive(Clone, Copy)]
struct Level {
    window_log: u32,
    depth: u32,
    lazy: bool,
}

fn level(n: u32) -> Level {
    match n.clamp(1, 9) {
        1 => Level { window_log: 19, depth: 2, lazy: false },
        2 => Level { window_log: 20, depth: 4, lazy: false },
        3 => Level { window_log: 21, depth: 8, lazy: true },
        4 => Level { window_log: 21, depth: 16, lazy: true },
        5 => Level { window_log: 21, depth: 32, lazy: true },
        6 => Level { window_log: 22, depth: 64, lazy: true },
        7 => Level { window_log: 22, depth: 128, lazy: true },
        8 => Level { window_log: 22, depth: 256, lazy: true },
        _ => Level { window_log: 22, depth: 1024, lazy: true },
    }
}

/// A zstd frame written to `W` as what is written to it comes: blocks of 128 KiB, the frame closed (its last block
/// and checksum) by [`ZstdEncoder::finish`].
pub struct ZstdEncoder<W: Write> {
    out: W,
    level: Level,
    /// The window behind what is pending, and what is pending.
    buf: Vec<u8>,
    /// Where in `buf` the pending input starts.
    pending: usize,
    /// `buf[0]`'s place in the whole input.
    base: u64,
    head: Vec<u32>,
    chain: Vec<u32>,
    repeats: [u64; 3],
    hash: Xxh64,
    /// The content's size, where known before (written in the frame's header).
    size: Option<u64>,
    started: bool,
}

impl<W: Write> ZstdEncoder<W> {
    /// The encoder writing to `out` at `level` (1, the fastest, to 9, the smallest; 3 zstd's default).
    pub fn new(out: W, level: u32) -> ZstdEncoder<W> {
        ZstdEncoder::with_size(out, level, None)
    }

    /// The same, the content's size known before (`Some`: written in the frame's header, the window no larger than
    /// it, so a decoder holds less; the content must then be that size).
    pub fn with_size(out: W, level: u32, size: Option<u64>) -> ZstdEncoder<W> {
        let mut level = self::level(level);
        if let Some(size) = size {
            let needed = 64 - size.max(1).saturating_sub(1).leading_zeros();
            level.window_log = level.window_log.min(needed.max(10));
        }
        ZstdEncoder {
            out,
            level,
            buf: Vec::new(),
            pending: 0,
            base: 0,
            head: vec![u32::MAX; 1 << HASH_LOG],
            chain: vec![u32::MAX; 1 << level.window_log],
            repeats: [1, 4, 8],
            hash: Xxh64::new(),
            size,
            started: false,
        }
    }

    fn window(&self) -> usize {
        1 << self.level.window_log
    }

    fn header(&mut self) -> io::Result<()> {
        if self.started {
            return Ok(());
        }
        self.started = true;
        let mut h = MAGIC.to_le_bytes().to_vec();
        // (the content checksum's flag; the size's field as large as it needs)
        let (flag, size) = match self.size {
            None => (0u8, Vec::new()),
            Some(s) if s < 256 => (0, Vec::new()),
            Some(s) if s < 65536 + 256 => (1, ((s - 256) as u16).to_le_bytes().to_vec()),
            Some(s) if s <= u64::from(u32::MAX) => (2, (s as u32).to_le_bytes().to_vec()),
            Some(s) => (3, s.to_le_bytes().to_vec()),
        };
        // (a size under 256: no field of its own outside single-segment frames, so it is left out)
        h.push((flag << 6) | 0x04);
        h.push(((self.level.window_log - 10) << 3) as u8);
        h.extend_from_slice(&size);
        self.out.write_all(&h)
    }

    /// The pending input's blocks written: with `last`, all of it, the last one marked (an empty one where nothing
    /// is left); else whole blocks while more than one is pending.
    fn blocks(&mut self, last: bool) -> io::Result<()> {
        self.header()?;
        loop {
            let left = self.buf.len() - self.pending;
            if !last && left <= MAX_BLOCK {
                return Ok(());
            }
            let len = left.min(MAX_BLOCK);
            let is_last = last && len == left;
            let block = if len == 0 { Block::Raw } else { self.block(self.pending, len) };
            let header = u32::from(is_last)
                | match &block {
                    Block::Raw => (len as u32) << 3,
                    Block::Rle(_) => 1 << 1 | (len as u32) << 3,
                    Block::Compressed(b) => 2 << 1 | (b.len() as u32) << 3,
                };
            self.out.write_all(&header.to_le_bytes()[..3])?;
            match block {
                Block::Raw => {
                    let (from, to) = (self.pending, self.pending + len);
                    self.out.write_all(&self.buf[from..to])?;
                }
                Block::Rle(b) => self.out.write_all(&[b])?,
                Block::Compressed(b) => self.out.write_all(&b)?,
            }
            self.pending += len;
            self.slide();
            if is_last {
                return Ok(());
            }
        }
    }

    /// What is past the window dropped (kept for the next blocks' matches otherwise).
    fn slide(&mut self) {
        let window = self.window();
        if self.pending > 2 * window + MAX_BLOCK {
            let drop = self.pending - window;
            self.buf.drain(..drop);
            self.pending -= drop;
            self.base += drop as u64;
        }
    }

    /// The input `buf[start..start + len]` as a block.
    fn block(&mut self, start: usize, len: usize) -> Block {
        let input = &self.buf[start..start + len];
        if len > 1 && input.iter().all(|&b| b == input[0]) {
            let byte = input[0];
            // (the matcher's tables still see it: later blocks may match it)
            self.insert_range(start, start + len);
            return Block::Rle(byte);
        }
        let saved = self.repeats;
        let (sequences, literals) = self.find_sequences(start, len);
        let mut out = encode_literals(&literals);
        match self.encode_sequences(&sequences, &mut out) {
            Some(()) if out.len() < len => Block::Compressed(out),
            _ => {
                self.repeats = saved;
                Block::Raw
            }
        }
    }

    #[inline]
    fn hash_at(&self, at: usize) -> usize {
        let v = u32::from_le_bytes(self.buf[at..at + 4].try_into().unwrap());
        (v.wrapping_mul(0x9E37_79B1) >> (32 - HASH_LOG)) as usize
    }

    #[inline]
    fn insert(&mut self, at: usize) {
        if at + 4 > self.buf.len() {
            return;
        }
        let h = self.hash_at(at);
        let abs = (self.base + at as u64) as u32;
        let mask = self.chain.len() - 1;
        self.chain[abs as usize & mask] = self.head[h];
        self.head[h] = abs;
    }

    fn insert_range(&mut self, from: usize, to: usize) {
        for at in from..to {
            self.insert(at);
        }
    }

    /// The longest match at `at` (its length and distance), the repeated offsets tried first, then `at`'s chain;
    /// matches end by `end`.
    fn best_match(&self, at: usize, end: usize, literal_length: usize) -> (usize, u64) {
        let common =
            |from: usize| self.buf[from..end].iter().zip(&self.buf[at..end]).take_while(|(a, b)| a == b).count();
        let (mut best_len, mut best_dist, mut repeated) = (0usize, 0u64, false);
        let window = self.window() as u64;
        let earliest = at as u64 + self.base;
        // (the repeated offsets: cheaper to code, so taken at a length as long)
        for (i, &rep) in self.repeats.iter().enumerate() {
            if (i == 0 && literal_length == 0) || rep as usize > at || rep > window {
                continue;
            }
            let len = common(at - rep as usize);
            if len >= MIN_MATCH && len > best_len {
                (best_len, best_dist, repeated) = (len, rep, true);
            }
        }
        if at + 4 > end {
            return (best_len, best_dist);
        }
        let mask = self.chain.len() - 1;
        let mut candidate = self.head[self.hash_at(at)];
        let mut depth = self.level.depth;
        while candidate != u32::MAX && depth > 0 {
            depth -= 1;
            let distance = (earliest as u32).wrapping_sub(candidate) as u64;
            if distance == 0 || distance > window || distance as usize > at {
                break;
            }
            let from = at - distance as usize;
            if self.buf[from + best_len.min(end - at - 1)] == self.buf[at + best_len.min(end - at - 1)] {
                let len = common(from);
                if len > best_len + usize::from(repeated) {
                    (best_len, best_dist, repeated) = (len, distance, false);
                    if at + len == end {
                        break;
                    }
                }
            }
            let next = self.chain[candidate as usize & mask];
            // (a chain only goes back: one that doesn't is an old slot's, past the window)
            if (earliest as u32).wrapping_sub(next) as u64 <= distance {
                break;
            }
            candidate = next;
        }
        if best_len < MIN_MATCH { (0, 0) } else { (best_len, best_dist) }
    }

    /// The block's sequences (literal length, offset's value as coded, match length) and its literals; the
    /// repeated offsets moved as the decoder will.
    fn find_sequences(&mut self, start: usize, len: usize) -> (Vec<(u32, u32, u32)>, Vec<u8>) {
        let end = start + len;
        let mut sequences = Vec::new();
        let mut literals = Vec::new();
        let (mut at, mut anchor) = (start, start);
        let mut misses = 0usize;
        while at + MIN_MATCH <= end {
            let (mut match_len, mut distance) = self.best_match(at, end, at - anchor);
            if match_len == 0 {
                self.insert(at);
                misses += 1;
                // (a long run without a match: stepped over faster)
                let step = 1 + (misses >> 6);
                for skipped in at + 1..(at + step).min(end) {
                    self.insert(skipped);
                }
                at += step;
                continue;
            }
            misses = 0;
            self.insert(at);
            if self.level.lazy && at + 1 + MIN_MATCH <= end {
                let (next_len, next_distance) = self.best_match(at + 1, end, at + 1 - anchor);
                if next_len > match_len + 1 {
                    at += 1;
                    self.insert(at);
                    (match_len, distance) = (next_len, next_distance);
                }
            }
            let literal_length = at - anchor;
            literals.extend_from_slice(&self.buf[anchor..at]);
            let of_value = self.offset_value(distance, literal_length == 0);
            sequences.push((literal_length as u32, of_value, match_len as u32));
            self.insert_range(at + 1, at + match_len);
            at += match_len;
            anchor = at;
        }
        for i in at..end {
            self.insert(i);
        }
        literals.extend_from_slice(&self.buf[anchor..end]);
        (sequences, literals)
    }

    /// The offset's value as coded (a repeated offset's 1 to 3, else the distance plus 3), the repeated offsets
    /// moved as the decoder moves them.
    fn offset_value(&mut self, distance: u64, no_literals: bool) -> u32 {
        let r = self.repeats;
        let index = if !no_literals && distance == r[0] {
            Some(1)
        } else if distance == r[1] {
            Some(2)
        } else if distance == r[2] {
            Some(3)
        } else if no_literals && distance + 1 == r[0] {
            Some(4)
        } else {
            None
        };
        match index {
            Some(index) => {
                let value = index - u32::from(no_literals);
                self.repeats = match index {
                    1 => r,
                    2 => [r[1], r[0], r[2]],
                    3 => [r[2], r[0], r[1]],
                    _ => [distance, r[0], r[1]],
                };
                value
            }
            None => {
                self.repeats = [distance, r[0], r[1]];
                distance as u32 + 3
            }
        }
    }

    /// The sequences section after the literals in `out`; `None` where it can't be written (none fits).
    fn encode_sequences(&self, sequences: &[(u32, u32, u32)], out: &mut Vec<u8>) -> Option<()> {
        let n = sequences.len();
        match n {
            0 => out.push(0),
            1..=127 => out.push(n as u8),
            128..=0x7EFF => out.extend_from_slice(&[(n >> 8) as u8 + 128, n as u8]),
            _ => out.extend_from_slice(&[255, (n - 0x7F00) as u8, ((n - 0x7F00) >> 8) as u8]),
        }
        if n == 0 {
            return Some(());
        }
        let codes: Vec<(u8, u8, u8)> = sequences
            .iter()
            .map(|&(ll, of, ml)| (code_of(&LL_BASE, ll), 31 - of.leading_zeros() as u8, code_of(&ML_BASE, ml)))
            .collect();
        let streams = [
            choose(codes.iter().map(|c| c.0), 35, LL_DEFAULT, 6, 9),
            choose(codes.iter().map(|c| c.1), 31, OF_DEFAULT, 5, 8),
            choose(codes.iter().map(|c| c.2), 52, ML_DEFAULT, 6, 9),
        ];
        out.push(streams[0].mode << 6 | streams[1].mode << 4 | streams[2].mode << 2);
        for s in &streams {
            out.extend_from_slice(&s.header);
        }
        let [ll, of, ml] = &streams;
        let mut w = BitWriter::new();
        let last = n - 1;
        let (mut s_ll, mut s_of, mut s_ml) =
            (ll.start(codes[last].0), of.start(codes[last].1), ml.start(codes[last].2));
        let extras = |w: &mut BitWriter, i: usize| {
            let (l, o, m) = sequences[i];
            let (lc, oc, mc) = codes[i];
            w.add(u64::from(l - LL_BASE[usize::from(lc)]), LL_BITS[usize::from(lc)]);
            w.add(u64::from(m - ML_BASE[usize::from(mc)]), ML_BITS[usize::from(mc)]);
            w.add(u64::from(o), u32::from(oc));
        };
        extras(&mut w, last);
        for i in (0..last).rev() {
            let (lc, oc, mc) = codes[i];
            s_of = of.encode(&mut w, s_of, oc);
            s_ml = ml.encode(&mut w, s_ml, mc);
            s_ll = ll.encode(&mut w, s_ll, lc);
            extras(&mut w, i);
        }
        ml.flush(&mut w, s_ml);
        of.flush(&mut w, s_of);
        ll.flush(&mut w, s_ll);
        out.extend_from_slice(&w.finish());
        Some(())
    }

    /// The input given so far written as whole blocks, the rest kept for the next ones.
    fn push(&mut self, data: &[u8]) -> io::Result<()> {
        if self.size.is_some_and(|size| self.base + (self.buf.len() + data.len()) as u64 > size) {
            return Err(io::Error::other("zstd: more written than the size said"));
        }
        self.hash.update(data);
        self.buf.extend_from_slice(data);
        if self.buf.len() - self.pending >= 2 * MAX_BLOCK {
            self.blocks(false)?;
        }
        Ok(())
    }

    /// The frame closed (its last block, its checksum) and `W` given back.
    pub fn finish(mut self) -> io::Result<W> {
        let total = self.base + self.buf.len() as u64;
        if let Some(size) = self.size
            && size != total
        {
            return Err(io::Error::other(format!("zstd: {total} bytes written, not the {size} said")));
        }
        self.blocks(true)?;
        let checksum = self.hash.finish() as u32;
        self.out.write_all(&checksum.to_le_bytes())?;
        self.out.flush()?;
        Ok(self.out)
    }
}

impl<W: Write> Write for ZstdEncoder<W> {
    fn write(&mut self, data: &[u8]) -> io::Result<usize> {
        self.push(data)?;
        Ok(data.len())
    }

    /// What was written so far, but for a block not yet whole (zstd's blocks are kept whole until the frame ends).
    fn flush(&mut self) -> io::Result<()> {
        self.out.flush()
    }
}

enum Block {
    Raw,
    Rle(u8),
    Compressed(Vec<u8>),
}

/// The code of `value`: the last of `bases` at or under it.
fn code_of(bases: &[u32], value: u32) -> u8 {
    (bases.partition_point(|&b| b <= value) - 1) as u8
}

/// A sequence stream's table as written: its mode, its header bytes, and how its symbols are encoded.
struct Stream {
    mode: u8,
    header: Vec<u8>,
    table: Option<EncodeTable>,
}

impl Stream {
    fn start(&self, symbol: u8) -> u32 {
        self.table.as_ref().map_or(0, |t| t.start(symbol))
    }

    fn encode(&self, w: &mut BitWriter, state: u32, symbol: u8) -> u32 {
        self.table.as_ref().map_or(0, |t| t.encode(w, state, symbol))
    }

    fn flush(&self, w: &mut BitWriter, state: u32) {
        if let Some(t) = &self.table {
            t.flush(w, state);
        }
    }
}

/// The bits a table of `norm` (at `log`) spends on `counts`, about; `None` where it can't code one of them.
fn cost(counts: &[u32], norm: &[i16], log: u32) -> Option<f64> {
    let mut bits = 0.0;
    for (s, &c) in counts.iter().enumerate() {
        if c == 0 {
            continue;
        }
        let n = match norm.get(s) {
            Some(&-1) => 1.0,
            Some(&n) if n > 0 => f64::from(n),
            _ => return None,
        };
        bits += f64::from(c) * (f64::from(log) - n.log2());
    }
    Some(bits)
}

/// The cheapest table for `symbols`: one symbol only (RLE), the predefined one, or one of their own.
fn choose(
    symbols: impl Iterator<Item = u8>,
    max_symbol: usize,
    default: &[i16],
    default_log: u32,
    max_log: u32,
) -> Stream {
    let mut counts = vec![0u32; max_symbol + 1];
    let mut total = 0usize;
    for s in symbols {
        counts[usize::from(s)] += 1;
        total += 1;
    }
    let used = counts.iter().filter(|&&c| c > 0).count();
    if used == 1 {
        let symbol = counts.iter().position(|&c| c > 0).unwrap() as u8;
        return Stream { mode: 1, header: vec![symbol], table: None };
    }
    let highest = counts.iter().rposition(|&c| c > 0).unwrap();
    let counts = &counts[..=highest];
    let log = fse::table_log(total, highest, max_log);
    let norm = fse::normalize(counts, log);
    let description = fse::write_description(&norm, log);
    let own = cost(counts, &norm, log).unwrap() + description.len() as f64 * 8.0;
    match cost(counts, default, default_log) {
        Some(predefined) if predefined <= own => {
            Stream { mode: 0, header: Vec::new(), table: Some(EncodeTable::new(default, default_log)) }
        }
        _ => Stream { mode: 2, header: description, table: Some(EncodeTable::new(&norm, log)) },
    }
}

/// A literals section's header: its type, its size format and sizes.
fn literals_header(kind: u8, size: usize) -> Vec<u8> {
    match size {
        0..=31 => vec![kind | (size << 3) as u8],
        32..=4095 => vec![kind | 1 << 2 | ((size & 15) << 4) as u8, (size >> 4) as u8],
        _ => vec![kind | 3 << 2 | ((size & 15) << 4) as u8, (size >> 4) as u8, (size >> 12) as u8],
    }
}

/// The literals section: Huffman-coded where that is smaller, one byte repeated (RLE), else raw.
fn encode_literals(literals: &[u8]) -> Vec<u8> {
    let n = literals.len();
    if n > 1 && literals.iter().all(|&b| b == literals[0]) {
        let mut out = literals_header(1, n);
        out.push(literals[0]);
        return out;
    }
    let raw = || {
        let mut out = literals_header(0, n);
        out.extend_from_slice(literals);
        out
    };
    if n < 64 {
        return raw();
    }
    let mut counts = [0u32; 256];
    for &l in literals {
        counts[usize::from(l)] += 1;
    }
    let Some(code) = HuffCode::new(&counts) else { return raw() };
    // (not worth a tree and its streams' headers)
    if code.cost(&counts) / 8 + 16 >= n as u64 {
        return raw();
    }
    let Some(tree) = code.description() else { return raw() };
    let four = n >= 256;
    let Some(streams) = code.encode(literals, four) else { return raw() };
    let compressed = tree.len() + streams.len();
    let (format, bytes) = match (four, n.max(compressed)) {
        (false, 0..=1023) => (0, 3),
        (true, 0..=1023) => (1, 3),
        (true, 0..=16383) => (2, 4),
        (true, _) => (3, 5),
        (false, _) => return raw(),
    };
    if compressed + bytes >= n + literals_header(0, n).len() {
        return raw();
    }
    let shift = if bytes == 3 {
        14
    } else if bytes == 4 {
        18
    } else {
        22
    };
    let value = 2u64 | (format as u64) << 2 | (n as u64) << 4 | (compressed as u64) << shift;
    let mut out = value.to_le_bytes()[..bytes].to_vec();
    out.extend_from_slice(&tree);
    out.extend_from_slice(&streams);
    out
}

/// `data` as one zstd frame at `level` (1 to 9), its size in its header.
pub fn compress(data: &[u8], level: u32) -> Vec<u8> {
    let mut encoder = ZstdEncoder::with_size(Vec::new(), level, Some(data.len() as u64));
    encoder.push(data).expect("writing to memory");
    encoder.finish().expect("writing to memory")
}
