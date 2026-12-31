//! zstd's Huffman coding of literals (RFC 8878 §4.2): the tree's description (its weights, given directly or
//! FSE-compressed, the last one implied), the decoding table, one or four streams decoded; and the encoder's side:
//! code lengths of at most 11 bits from the counts, their description, the streams written.

use super::bits::BackwardBits;
#[cfg(feature = "write")]
use super::bits::BitWriter;
#[cfg(feature = "write")]
use super::fse::EncodeTable;
use super::fse::{self, DecodeTable, high_bit};

/// The longest code.
pub(super) const MAX_BITS: u32 = 11;

/// A decoding table: `1 << max_bits` entries, each a symbol and its code's length.
#[derive(Clone, Debug, Default)]
pub(super) struct HuffTable {
    pub max_bits: u32,
    entries: Vec<(u8, u8)>,
}

/// The weights' FSE table's largest accuracy log.
const WEIGHTS_LOG: u32 = 6;

/// A tree's description read: its table and how many bytes it took.
pub(super) fn read_tree(data: &[u8]) -> Option<(HuffTable, usize)> {
    let header = usize::from(*data.first()?);
    let (weights, took) = if header >= 128 {
        let count = header - 127;
        let bytes = data.get(1..1 + count.div_ceil(2))?;
        let weights = (0..count).map(|i| if i % 2 == 0 { bytes[i / 2] >> 4 } else { bytes[i / 2] & 15 }).collect();
        (weights, 1 + count.div_ceil(2))
    } else {
        let body = data.get(1..1 + header)?;
        (fse_weights(body)?, 1 + header)
    };
    Some((HuffTable::from_weights(&weights)?, took))
}

/// The FSE-compressed weights (two interleaved states), at most 255.
fn fse_weights(body: &[u8]) -> Option<Vec<u8>> {
    let (norm, log, took) = fse::read_description(body, WEIGHTS_LOG, 15)?;
    let table = DecodeTable::new(&norm, log)?;
    let mut bits = BackwardBits::new(body.get(took..)?)?;
    let mut state1 = bits.read(log) as usize;
    let mut state2 = bits.read(log) as usize;
    let mut out = Vec::new();
    let step = |state: &mut usize, bits: &mut BackwardBits| {
        let d = table.states[*state];
        *state = usize::from(d.base) + bits.read(u32::from(d.bits)) as usize;
        d.symbol
    };
    loop {
        if out.len() + 2 > 255 {
            return None;
        }
        out.push(step(&mut state1, &mut bits));
        if bits.overflowed() {
            out.push(table.states[state2].symbol);
            break;
        }
        out.push(step(&mut state2, &mut bits));
        if bits.overflowed() {
            out.push(table.states[state1].symbol);
            break;
        }
    }
    Some(out)
}

impl HuffTable {
    /// The table of the weights given (the last symbol's implied).
    pub(super) fn from_weights(weights: &[u8]) -> Option<HuffTable> {
        if weights.len() > 255 || weights.iter().any(|&w| w > MAX_BITS as u8) {
            return None;
        }
        let total: u32 = weights.iter().filter(|&&w| w > 0).map(|&w| 1 << (w - 1)).sum();
        if total == 0 {
            return None;
        }
        let max_bits = high_bit(total) + 1;
        if max_bits > MAX_BITS {
            return None;
        }
        let left = (1u32 << max_bits) - total;
        if !left.is_power_of_two() {
            return None;
        }
        let mut weights = weights.to_vec();
        weights.push((high_bit(left) + 1) as u8);
        let bits: Vec<u32> = weights.iter().map(|&w| if w > 0 { max_bits + 1 - u32::from(w) } else { 0 }).collect();
        let mut rank_count = [0u32; MAX_BITS as usize + 2];
        for &b in &bits {
            rank_count[b as usize] += 1;
        }
        let mut rank_start = [0u32; MAX_BITS as usize + 2];
        for i in (1..=max_bits as usize).rev() {
            rank_start[i - 1] = rank_start[i] + rank_count[i] * (1 << (max_bits as usize - i));
        }
        let mut entries = vec![(0u8, 0u8); 1 << max_bits];
        for (symbol, &b) in bits.iter().enumerate() {
            if b == 0 {
                continue;
            }
            let start = rank_start[b as usize] as usize;
            let len = 1usize << (max_bits - b);
            entries[start..start + len].fill((symbol as u8, b as u8));
            rank_start[b as usize] += len as u32;
        }
        Some(HuffTable { max_bits, entries })
    }

    /// One stream of `count` literals decoded onto `out`.
    pub(super) fn decode_stream(&self, stream: &[u8], count: usize, out: &mut Vec<u8>) -> Option<()> {
        let mut bits = BackwardBits::new(stream)?;
        let mask = (1usize << self.max_bits) - 1;
        let mut state = bits.read(self.max_bits) as usize;
        let end = -(self.max_bits as i64);
        for _ in 0..count {
            if bits.left() <= end {
                return None;
            }
            let (symbol, n) = self.entries[state];
            out.push(symbol);
            state = ((state << n) | bits.read(u32::from(n)) as usize) & mask;
        }
        (bits.left() == end).then_some(())
    }

    /// `regenerated` literals decoded from one stream or four (with their jump table).
    pub(super) fn decode(&self, data: &[u8], regenerated: usize, four: bool, out: &mut Vec<u8>) -> Option<()> {
        if !four {
            return self.decode_stream(data, regenerated, out);
        }
        let jump = data.get(..6)?;
        let sizes = [0, 2, 4].map(|i| usize::from(u16::from_le_bytes([jump[i], jump[i + 1]])));
        let total: usize = sizes.iter().sum::<usize>() + 6;
        if total > data.len() {
            return None;
        }
        let each = regenerated.div_ceil(4);
        let last = regenerated.checked_sub(3 * each)?;
        let mut at = 6;
        for (i, size) in sizes.into_iter().chain([data.len() - total]).enumerate() {
            self.decode_stream(&data[at..at + size], if i == 3 { last } else { each }, out)?;
            at += size;
        }
        Some(())
    }
}

#[cfg(feature = "write")]
/// An encoder's Huffman code: each symbol's code and its length (0: not used).
pub(super) struct HuffCode {
    pub max_bits: u32,
    codes: Vec<(u16, u8)>,
}

#[cfg(feature = "write")]
impl HuffCode {
    /// The code of `counts` (two symbols used at least), its lengths at most [`MAX_BITS`]; `None` for fewer.
    pub(super) fn new(counts: &[u32; 256]) -> Option<HuffCode> {
        let used: Vec<usize> = (0..256).filter(|&s| counts[s] > 0).collect();
        if used.len() < 2 {
            return None;
        }
        let mut lengths = huffman_lengths(counts, &used);
        limit_lengths(&mut lengths, &used, counts, MAX_BITS);
        let max_bits = used.iter().map(|&s| lengths[s]).max().unwrap();
        // (the codes the decoder's table gives: the longest first, each length's in symbol order)
        let mut rank_count = [0u32; MAX_BITS as usize + 2];
        for &s in &used {
            rank_count[lengths[s] as usize] += 1;
        }
        let mut rank_start = [0u32; MAX_BITS as usize + 2];
        for i in (1..=max_bits as usize).rev() {
            rank_start[i - 1] = rank_start[i] + rank_count[i] * (1 << (max_bits as usize - i));
        }
        let mut codes = vec![(0u16, 0u8); 256];
        for &s in &used {
            let b = lengths[s];
            codes[s] = ((rank_start[b as usize] >> (max_bits - b)) as u16, b as u8);
            rank_start[b as usize] += 1 << (max_bits - b);
        }
        Some(HuffCode { max_bits, codes })
    }

    /// Each symbol's weight up to the last one used (the decoder's description, the last implied by the others).
    fn weights(&self) -> Vec<u8> {
        let last = (0..256).rev().find(|&s| self.codes[s].1 > 0).unwrap();
        (0..last)
            .map(|s| if self.codes[s].1 > 0 { (self.max_bits + 1 - u32::from(self.codes[s].1)) as u8 } else { 0 })
            .collect()
    }

    /// The tree's description: the weights directly where they fit (128 at most), else FSE-compressed; `None` where
    /// neither fits.
    pub(super) fn description(&self) -> Option<Vec<u8>> {
        let weights = self.weights();
        let compressed = compress_weights(&weights);
        let direct = (weights.len() <= 128).then(|| {
            let mut out = vec![(127 + weights.len()) as u8];
            out.extend(weights.chunks(2).map(|p| (p[0] << 4) | p.get(1).copied().unwrap_or(0)));
            out
        });
        match (direct, compressed) {
            (Some(d), Some(c)) => Some(if c.len() < d.len() { c } else { d }),
            (d, c) => d.or(c),
        }
    }

    /// The bits `counts` take coded.
    pub(super) fn cost(&self, counts: &[u32; 256]) -> u64 {
        (0..256).map(|s| u64::from(counts[s]) * u64::from(self.codes[s].1)).sum()
    }

    /// One stream of `literals`.
    fn stream(&self, literals: &[u8]) -> Vec<u8> {
        let mut w = BitWriter::new();
        for &l in literals.iter().rev() {
            let (code, n) = self.codes[usize::from(l)];
            w.add(u64::from(code), u32::from(n));
        }
        w.finish()
    }

    /// `literals` as one stream, or four with their jump table; `None` where a stream of the four is over 64 KiB.
    pub(super) fn encode(&self, literals: &[u8], four: bool) -> Option<Vec<u8>> {
        if !four {
            return Some(self.stream(literals));
        }
        let each = literals.len().div_ceil(4);
        let streams: Vec<Vec<u8>> = literals.chunks(each.max(1)).map(|c| self.stream(c)).collect();
        if streams.len() != 4 {
            return None;
        }
        let mut out = Vec::new();
        for s in &streams[..3] {
            out.extend_from_slice(&u16::try_from(s.len()).ok()?.to_le_bytes());
        }
        for s in streams {
            out.extend_from_slice(&s);
        }
        Some(out)
    }
}

#[cfg(feature = "write")]
/// The weights FSE-compressed (a header byte under 128), checked by decoding them; `None` where it doesn't fit.
fn compress_weights(weights: &[u8]) -> Option<Vec<u8>> {
    if weights.len() < 2 {
        return None;
    }
    let mut counts = [0u32; 13];
    for &w in weights {
        counts[usize::from(w)] += 1;
    }
    let max_symbol = (0..13).rev().find(|&s| counts[s] > 0).unwrap();
    let counts = &counts[..=max_symbol];
    if counts.iter().filter(|&&c| c > 0).count() < 2 {
        return None;
    }
    let log = fse::table_log(weights.len(), max_symbol, WEIGHTS_LOG);
    let norm = fse::normalize(counts, log);
    let table = EncodeTable::new(&norm, log);
    let mut w = BitWriter::new();
    let mut symbols = weights.iter().rev().copied();
    let (mut state1, mut state2);
    if weights.len() % 2 == 1 {
        state1 = table.start(symbols.next().unwrap());
        state2 = table.start(symbols.next().unwrap());
        state1 = table.encode(&mut w, state1, symbols.next().unwrap());
    } else {
        state2 = table.start(symbols.next().unwrap());
        state1 = table.start(symbols.next().unwrap());
    }
    while let Some(s) = symbols.next() {
        state2 = table.encode(&mut w, state2, s);
        state1 = table.encode(&mut w, state1, symbols.next().unwrap());
    }
    table.flush(&mut w, state2);
    table.flush(&mut w, state1);
    let mut body = fse::write_description(&norm, log);
    body.extend_from_slice(&w.finish());
    if body.len() >= 128 || fse_weights(&body).as_deref() != Some(weights) {
        return None;
    }
    let mut out = vec![body.len() as u8];
    out.extend_from_slice(&body);
    Some(out)
}

#[cfg(feature = "write")]
/// Huffman's code lengths of the symbols `used` (two at least), unlimited.
fn huffman_lengths(counts: &[u32; 256], used: &[usize]) -> [u32; 256] {
    use std::cmp::Reverse;
    use std::collections::BinaryHeap;
    // (nodes: the leaves, then the joined ones; each one's parent)
    let mut parent = vec![usize::MAX; used.len() * 2];
    let mut heap: BinaryHeap<Reverse<(u64, usize)>> =
        used.iter().enumerate().map(|(i, &s)| Reverse((u64::from(counts[s]), i))).collect();
    let mut next = used.len();
    while heap.len() > 1 {
        let Reverse((a, i)) = heap.pop().unwrap();
        let Reverse((b, j)) = heap.pop().unwrap();
        parent[i] = next;
        parent[j] = next;
        heap.push(Reverse((a + b, next)));
        next += 1;
    }
    let root = next - 1;
    let mut depth = vec![0u32; next];
    for n in (0..root).rev() {
        depth[n] = depth[parent[n]] + 1;
    }
    let mut lengths = [0u32; 256];
    for (i, &s) in used.iter().enumerate() {
        lengths[s] = depth[i];
    }
    lengths
}

#[cfg(feature = "write")]
/// The lengths cut to `max` bits at most, the code kept complete (Kraft's sum exactly one): the longest first cut,
/// what that overspends paid by lengthening the least frequent of the shorter codes, what is left over given back
/// to the most frequent.
fn limit_lengths(lengths: &mut [u32; 256], used: &[usize], counts: &[u32; 256], max: u32) {
    let unit = |len: u32| 1u64 << (max - len);
    for &s in used {
        lengths[s] = lengths[s].min(max);
    }
    let full = 1u64 << max;
    let mut sum: u64 = used.iter().map(|&s| unit(lengths[s])).sum();
    // (by count, the least frequent first)
    let mut order = used.to_vec();
    order.sort_by_key(|&s| (counts[s], std::cmp::Reverse(s)));
    while sum > full {
        // (lengthening a code of `len` bits saves unit(len + 1))
        let s = *order.iter().find(|&&s| lengths[s] < max).unwrap();
        sum -= unit(lengths[s] + 1);
        lengths[s] += 1;
    }
    for &s in order.iter().rev() {
        while lengths[s] > 1 && sum + unit(lengths[s]) <= full {
            sum += unit(lengths[s]);
            lengths[s] -= 1;
        }
    }
    debug_assert_eq!(sum, full);
}

#[cfg(test)]
mod tests {
    use super::*;

    fn round_trip(literals: &[u8], four: bool) {
        let mut counts = [0u32; 256];
        for &l in literals {
            counts[usize::from(l)] += 1;
        }
        let code = HuffCode::new(&counts).unwrap();
        let description = code.description().unwrap();
        let (table, took) = read_tree(&description).unwrap();
        assert_eq!(took, description.len());
        let streams = code.encode(literals, four).unwrap();
        let mut out = Vec::new();
        table.decode(&streams, literals.len(), four, &mut out).unwrap();
        assert_eq!(out, literals);
    }

    #[test]
    fn literals_round_trip() {
        let text = b"the quick brown fox jumps over the lazy dog, again and again and again".repeat(20);
        round_trip(&text, false);
        round_trip(&text, true);
        // (every byte, skewed: the weights FSE-compressed, the codes limited to 11 bits)
        let skewed: Vec<u8> =
            (0..60_000u32).map(|i| ((i * i) % 251).min((i % 7) * 40) as u8 ^ ((i % 256 == 0) as u8 * 200)).collect();
        round_trip(&skewed, true);
        let fib: Vec<u8> = (0..30u8)
            .flat_map(|s| {
                std::iter::repeat_n(
                    s,
                    [
                        1usize, 1, 2, 3, 5, 8, 13, 21, 34, 55, 89, 144, 233, 377, 610, 987, 1597, 2584, 4181, 6765,
                        10946, 17711, 28657, 46368, 75025, 121393, 196418, 317811, 514229, 832040,
                    ][s as usize]
                        .min(40_000),
                )
            })
            .collect();
        round_trip(&fib, true);
    }

    #[test]
    fn lengths_are_limited_and_complete() {
        let mut counts = [0u32; 256];
        let mut f = (1u32, 1u32);
        for c in counts.iter_mut().take(40) {
            *c = f.0;
            f = (f.1, f.0.saturating_add(f.1).min(1 << 30));
        }
        let code = HuffCode::new(&counts).unwrap();
        assert!(code.max_bits <= MAX_BITS);
        let kraft: f64 = code.codes.iter().filter(|c| c.1 > 0).map(|c| 0.5f64.powi(i32::from(c.1))).sum();
        assert!((kraft - 1.0).abs() < 1e-12);
    }

    #[test]
    fn damaged_trees_are_refused() {
        // (weights whose sum leaves a remainder that isn't a power of two)
        assert!(HuffTable::from_weights(&[2, 2, 1]).is_none());
        assert!(read_tree(&[]).is_none());
        assert!(read_tree(&[130, 0x12]).is_none());
    }
}
