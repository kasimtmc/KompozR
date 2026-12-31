//! Finite State Entropy (RFC 8878 §4.1): a table's description read and written, its decoding table built from the
//! normalized counts (each symbol's share of `1 << accuracy_log` states, `-1` for "less than one"), and its encoding
//! table (zstd's own construction, so what the encoder writes is what any decoder reads).

#[cfg(feature = "write")]
use super::bits::BitWriter;
use super::bits::ForwardBits;

/// A state of a decoding table: its symbol, and how the next state is found (`base` plus `bits` bits read).
#[derive(Clone, Copy, Default, Debug)]
pub(super) struct DecodeState {
    pub symbol: u8,
    pub bits: u8,
    pub base: u16,
}

/// A decoding table: `1 << log` states.
#[derive(Clone, Debug, Default)]
pub(super) struct DecodeTable {
    pub log: u32,
    pub states: Vec<DecodeState>,
}

/// The highest bit set's place (`n` > 0).
pub(super) fn high_bit(n: u32) -> u32 {
    31 - n.leading_zeros()
}

/// Where each state's symbol goes: the symbols of `-1` at the table's end, the others spread over it with zstd's
/// step. The table's size is `1 << log`; `None` where the counts don't fill it.
fn spread(norm: &[i16], log: u32) -> Option<Vec<u8>> {
    let size = 1usize << log;
    let mut symbols = vec![0u8; size];
    let mut high = size - 1;
    for (s, &n) in norm.iter().enumerate() {
        if n == -1 {
            symbols[high] = s as u8;
            high = high.checked_sub(1)?;
        }
    }
    let step = (size >> 1) + (size >> 3) + 3;
    let mask = size - 1;
    let mut pos = 0;
    for (s, &n) in norm.iter().enumerate() {
        for _ in 0..n.max(0) {
            symbols[pos] = s as u8;
            pos = (pos + step) & mask;
            while pos > high {
                pos = (pos + step) & mask;
            }
        }
    }
    (pos == 0).then_some(symbols)
}

impl DecodeTable {
    /// The table of the normalized counts `norm` (summing to `1 << log`, `-1` counted as one).
    pub(super) fn new(norm: &[i16], log: u32) -> Option<DecodeTable> {
        let total: i32 = norm.iter().map(|&n| i32::from(n.unsigned_abs())).sum();
        if total != 1 << log || norm.len() > 256 {
            return None;
        }
        let size = 1u32 << log;
        let symbols = spread(norm, log)?;
        let mut next: Vec<u32> = norm.iter().map(|&n| if n == -1 { 1 } else { n.max(0) as u32 }).collect();
        let states = symbols
            .iter()
            .map(|&s| {
                let state = next[usize::from(s)];
                next[usize::from(s)] += 1;
                let bits = log - high_bit(state);
                DecodeState { symbol: s, bits: bits as u8, base: ((state << bits) - size) as u16 }
            })
            .collect();
        Some(DecodeTable { log, states })
    }

    /// The table of one symbol only (a sequence section's RLE mode): no bits read.
    pub(super) fn single(symbol: u8) -> DecodeTable {
        DecodeTable { log: 0, states: vec![DecodeState { symbol, bits: 0, base: 0 }] }
    }
}

/// A table's description read (§4.1.1): its accuracy log (at most `max_log`) and normalized counts (symbols up to
/// `max_symbol`), and how many bytes it took. `None` where it is damaged.
pub(super) fn read_description(data: &[u8], max_log: u32, max_symbol: usize) -> Option<(Vec<i16>, u32, usize)> {
    let mut bits = ForwardBits::new(data);
    let log = bits.read(4)? + 5;
    if log > max_log {
        return None;
    }
    let mut remaining: i32 = 1 << log;
    let mut norm = Vec::new();
    while remaining > 0 && norm.len() <= max_symbol {
        let n = high_bit((remaining + 1) as u32) + 1;
        let mut value = bits.read(n)? as i32;
        let lower_mask = (1i32 << (n - 1)) - 1;
        let threshold = (1i32 << n) - 1 - (remaining + 1);
        if (value & lower_mask) < threshold {
            bits.rewind();
            value &= lower_mask;
        } else if value > lower_mask {
            value -= threshold;
        }
        let proba = value - 1;
        remaining -= proba.abs();
        norm.push(proba as i16);
        if proba == 0 {
            loop {
                let repeat = bits.read(2)?;
                for _ in 0..repeat {
                    if norm.len() > max_symbol {
                        return None;
                    }
                    norm.push(0);
                }
                if repeat != 3 {
                    break;
                }
            }
        }
    }
    if remaining != 0 || norm.len() > max_symbol + 1 {
        return None;
    }
    Some((norm, log, bits.bytes_read()))
}

#[cfg(feature = "write")]
/// A table's description written: the reverse of [`read_description`].
pub(super) fn write_description(norm: &[i16], log: u32) -> Vec<u8> {
    let mut w = BitWriter::new();
    w.add(u64::from(log - 5), 4);
    let mut remaining: i32 = 1 << log;
    let mut s = 0;
    while remaining > 0 {
        let proba = i32::from(norm[s]);
        let value = proba + 1;
        let n = high_bit((remaining + 1) as u32) + 1;
        let lower_mask = (1i32 << (n - 1)) - 1;
        let threshold = (1i32 << n) - 1 - (remaining + 1);
        if value < threshold {
            w.add(value as u64, n - 1);
        } else if value <= lower_mask {
            w.add(value as u64, n);
        } else {
            w.add((value + threshold) as u64, n);
        }
        remaining -= proba.abs();
        s += 1;
        if proba == 0 {
            let mut zeros = norm[s..].iter().take_while(|&&n| n == 0).count();
            s += zeros;
            while zeros >= 3 {
                w.add(3, 2);
                zeros -= 3;
            }
            w.add(zeros as u64, 2);
        }
    }
    w.finish_forward()
}

#[cfg(feature = "write")]
/// `counts` (of `total` symbols) normalized to `1 << log` states, each symbol seen at least one.
pub(super) fn normalize(counts: &[u32], log: u32) -> Vec<i16> {
    let size = 1i64 << log;
    let total: i64 = counts.iter().map(|&c| i64::from(c)).sum();
    let mut norm: Vec<i16> = counts
        .iter()
        .map(|&c| if c == 0 { 0 } else { ((i64::from(c) * size + total / 2) / total).max(1) as i16 })
        .collect();
    let sum: i64 = norm.iter().map(|&n| i64::from(n)).sum();
    // (the rounding's difference given to the largest share, or taken from the largest ones a state at a time: each
    // share then changes the least for its size; the caller's log has room for one state a symbol)
    if sum < size {
        let largest = (0..norm.len()).max_by_key(|&s| norm[s]).unwrap();
        norm[largest] += (size - sum) as i16;
    }
    for _ in size..sum {
        let largest = (0..norm.len()).max_by_key(|&s| norm[s]).unwrap();
        norm[largest] -= 1;
    }
    norm
}

#[cfg(feature = "write")]
/// The accuracy log for `total` symbols of which the highest is `max_symbol`: as zstd chooses it, at most `max_log`.
pub(super) fn table_log(total: usize, max_symbol: usize, max_log: u32) -> u32 {
    let from_size = if total > 1 { high_bit((total - 1) as u32).saturating_sub(2) } else { 5 };
    let least = high_bit(max_symbol.max(1) as u32) + 2;
    from_size.max(least).clamp(5, max_log)
}

#[cfg(feature = "write")]
/// An encoding table (zstd's `FSE_CTable`): the next states, and per symbol how many bits a state gives out.
pub(super) struct EncodeTable {
    pub log: u32,
    states: Vec<u16>,
    /// Per symbol: `(delta_bits, delta_state)`.
    transforms: Vec<(u32, i32)>,
}

#[cfg(feature = "write")]
impl EncodeTable {
    pub(super) fn new(norm: &[i16], log: u32) -> EncodeTable {
        let size = 1u32 << log;
        let symbols = spread(norm, log).expect("normalized counts fill their table");
        let mut cumulative = vec![0u32; norm.len() + 1];
        for (s, &n) in norm.iter().enumerate() {
            cumulative[s + 1] = cumulative[s] + if n == -1 { 1 } else { n.max(0) as u32 };
        }
        let mut states = vec![0u16; size as usize];
        let mut at = cumulative.clone();
        for (u, &s) in symbols.iter().enumerate() {
            states[at[usize::from(s)] as usize] = (size + u as u32) as u16;
            at[usize::from(s)] += 1;
        }
        let mut total = 0i32;
        let transforms = norm
            .iter()
            .map(|&n| match n {
                0 => (((log + 1) << 16) - size, 0),
                -1 | 1 => {
                    let t = ((log << 16) - size, total - 1);
                    total += 1;
                    t
                }
                n => {
                    let n = n as u32;
                    let max_bits_out = log - high_bit(n - 1);
                    let min_state_plus = n << max_bits_out;
                    let t = ((max_bits_out << 16).wrapping_sub(min_state_plus), total - n as i32);
                    total += n as i32;
                    t
                }
            })
            .collect();
        EncodeTable { log, states, transforms }
    }

    /// The state that starts with `symbol` (the last one encoded, the first one decoded).
    pub(super) fn start(&self, symbol: u8) -> u32 {
        let (delta_bits, delta_state) = self.transforms[usize::from(symbol)];
        let bits_out = (delta_bits + (1 << 15)) >> 16;
        let value = (bits_out << 16).wrapping_sub(delta_bits);
        u32::from(self.states[((value >> bits_out) as i32 + delta_state) as usize])
    }

    /// `symbol` encoded from `state`: the bits given out written, the new state.
    #[inline]
    pub(super) fn encode(&self, w: &mut BitWriter, state: u32, symbol: u8) -> u32 {
        let (delta_bits, delta_state) = self.transforms[usize::from(symbol)];
        let bits_out = (state.wrapping_add(delta_bits)) >> 16;
        w.add(u64::from(state), bits_out);
        u32::from(self.states[((state >> bits_out) as i32 + delta_state) as usize])
    }

    /// The last state written (the first one the decoder reads).
    pub(super) fn flush(&self, w: &mut BitWriter, state: u32) {
        w.add(u64::from(state), self.log);
    }
}

#[cfg(test)]
mod tests {
    use super::super::bits::BackwardBits;
    use super::*;

    #[test]
    fn descriptions_round_trip() {
        for (norm, log) in [
            (
                vec![
                    4i16, 3, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 1, 1, 1, 2, 2, 2, 2, 2, 2, 2, 2, 2, 3, 2, 1, 1, 1, 1, 1,
                    -1, -1, -1, -1,
                ],
                6,
            ),
            (vec![20, 0, 0, 0, 0, 0, 0, 0, 0, 1, 0, 0, 5, -1, 0, 0, 0, 5], 5),
            (vec![0, 0, 0, 0, 32], 5),
        ] {
            let bytes = write_description(&norm, log);
            let (read, read_log, took) = read_description(&bytes, 9, 52).unwrap();
            assert_eq!((read, read_log, took), (norm.clone(), log, bytes.len()), "{norm:?}");
        }
        // (counts not filling the table)
        assert!(read_description(&[0x00, 0x00, 0x00], 9, 35).is_none());
    }

    #[test]
    fn what_is_encoded_decodes() {
        let message: Vec<u8> = (0..2000u32).map(|i| [0u8, 0, 0, 1, 1, 2, 3, 0, 4, 1][(i * 7 % 10) as usize]).collect();
        let mut counts = vec![0u32; 5];
        for &m in &message {
            counts[usize::from(m)] += 1;
        }
        let log = table_log(message.len(), 4, 9);
        let norm = normalize(&counts, log);
        assert_eq!(norm.iter().map(|&n| i32::from(n)).sum::<i32>(), 1 << log);
        let encode = EncodeTable::new(&norm, log);
        let decode = DecodeTable::new(&norm, log).unwrap();
        let mut w = BitWriter::new();
        let mut state = encode.start(*message.last().unwrap());
        for &m in message[..message.len() - 1].iter().rev() {
            state = encode.encode(&mut w, state, m);
        }
        encode.flush(&mut w, state);
        let bytes = w.finish();
        let mut r = BackwardBits::new(&bytes).unwrap();
        let mut state = r.read(log) as usize;
        let mut out = Vec::new();
        for i in 0..message.len() {
            let d = decode.states[state];
            out.push(d.symbol);
            if i + 1 < message.len() {
                state = usize::from(d.base) + r.read(u32::from(d.bits)) as usize;
            }
        }
        assert_eq!(out, message);
        assert_eq!(r.left(), 0);
        assert!(bytes.len() < message.len() / 3, "{} bytes", bytes.len());
    }
}
