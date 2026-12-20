//! Codebooks (specification section 3): the Huffman tree of each book's entries, built from the codeword lengths,
//! and the value vectors of the books used for vector quantization (lookup types 1 and 2).

use crate::bits::{BitReader, ilog};
use crate::{Error, Result};

/// Codewords up to this many bits are found with one table lookup; longer ones by a binary search.
const TABLE_BITS: u32 = 10;
/// Value vectors of books with more values than this are computed when used instead of kept in a table.
const MAX_TABLE_VALUES: usize = 1 << 20;
/// The most entries all of a stream's codebooks may have together (encoders use a few thousand): a short hostile
/// header must not make the decoder allocate gigabytes.
pub(crate) const MAX_TOTAL_ENTRIES: usize = 1 << 22;

/// A codebook of the setup header.
pub(crate) struct Codebook {
    /// The number of values in each entry's vector.
    pub dim: usize,
    pub entries: u32,
    /// Whether the book has value vectors (lookup type 1 or 2).
    pub has_values: bool,
    /// Bits of the first-level table.
    table_bits: u32,
    /// Indexed by the next `table_bits` bits in reading order (the first bit read as the most significant):
    /// `(entry + 1) << 6 | length` for codewords that short, 0 otherwise.
    table: Vec<u32>,
    /// The longer codewords: `(codeword aligned to bit 31, length, entry)`, sorted.
    long: Vec<(u32, u8, u32)>,
    /// A book with one used entry: `(entry, length)` (its codeword is all its bits, whatever they are).
    single: Option<(u32, u32)>,
    /// Whether any entry is used.
    any: bool,
    lookup: Lookup,
}

/// How a book's value vectors are found.
enum Lookup {
    None,
    /// Every entry's vector, `dim` values each.
    Table(Vec<f32>),
    /// Computed when used (books too large for a table).
    Computed {
        kind: u8,
        min: f32,
        delta: f32,
        sequence: bool,
        lookup_values: u32,
        multiplicands: Vec<u32>,
    },
}

/// The specification's `float32_unpack`, clamped as libvorbis's is.
fn float32_unpack(x: u32) -> f32 {
    let mantissa = (x & 0x1f_ffff) as f64;
    let mantissa = if x & 0x8000_0000 != 0 { -mantissa } else { mantissa };
    let exponent = (((x & 0x7fe0_0000) >> 21) as i32 - 788).clamp(-63, 63);
    (mantissa * 2f64.powi(exponent)) as f32
}

/// The specification's `lookup1_values`: the largest `r` with `r^dim <= entries`.
fn lookup1_values(entries: u32, dim: usize) -> u32 {
    // Whether r^dim <= entries.
    let fits = |r: u64| {
        let mut p = 1u64;
        for _ in 0..dim {
            p *= r;
            if p > entries as u64 {
                return false;
            }
        }
        true
    };
    let mut r = (entries as f64).powf(1.0 / dim as f64).floor() as u64;
    while r > 0 && !fits(r) {
        r -= 1;
    }
    while fits(r + 1) {
        r += 1;
    }
    r as u32
}

impl Codebook {
    /// Reads a codebook from the setup header; `budget` is the number of entries the stream's books may still
    /// have.
    pub fn read(r: &mut BitReader, budget: &mut usize) -> Result<Codebook> {
        let rd = |r: &mut BitReader, n| r.read(n).ok_or(Error::Truncated);
        if rd(r, 24)? != 0x56_4342 {
            return Err(Error::Invalid("codebook sync pattern"));
        }
        let dim = rd(r, 16)? as usize;
        let entries = rd(r, 24)?;
        // libvorbis's bound: books this large are not made by any encoder.
        if ilog(dim as u32) + ilog(entries) > 24 {
            return Err(Error::Invalid("codebook too large"));
        }
        *budget = budget.checked_sub(entries as usize).ok_or(Error::Unsupported("codebooks too large"))?;
        let ordered = rd(r, 1)? != 0;
        let mut lengths: Vec<u8>;
        if !ordered {
            let sparse = rd(r, 1)? != 0;
            // Every entry takes at least one bit (five when not sparse): a short header can't claim many.
            if entries as usize > r.bits_left() / if sparse { 1 } else { 5 } {
                return Err(Error::Truncated);
            }
            lengths = vec![0; entries as usize];
            for length in lengths.iter_mut() {
                if !sparse || rd(r, 1)? != 0 {
                    *length = rd(r, 5)? as u8 + 1;
                }
            }
        } else {
            lengths = vec![0; entries as usize];
            let mut current = 0u32;
            let mut length = rd(r, 5)? + 1;
            while current < entries {
                if length > 32 {
                    return Err(Error::Invalid("codebook codeword length"));
                }
                let number = rd(r, ilog(entries - current))?;
                if number > entries - current {
                    return Err(Error::Invalid("codebook lengths"));
                }
                lengths[current as usize..(current + number) as usize].fill(length as u8);
                current += number;
                length += 1;
            }
        }
        let kind = rd(r, 4)? as u8;
        let lookup = match kind {
            0 => Lookup::None,
            1 | 2 => {
                if dim == 0 {
                    return Err(Error::Invalid("codebook dimensions"));
                }
                let min = float32_unpack(rd(r, 32)?);
                let delta = float32_unpack(rd(r, 32)?);
                let value_bits = rd(r, 4)? + 1;
                let sequence = rd(r, 1)? != 0;
                let lookup_values =
                    if kind == 1 { lookup1_values(entries, dim) } else { entries.saturating_mul(dim as u32) };
                if lookup_values as usize > r.bits_left() / value_bits as usize {
                    return Err(Error::Truncated);
                }
                let mut multiplicands = Vec::with_capacity(lookup_values as usize);
                for _ in 0..lookup_values {
                    multiplicands.push(rd(r, value_bits)?);
                }
                Lookup::Computed { kind, min, delta, sequence, lookup_values, multiplicands }
            }
            _ => return Err(Error::Invalid("codebook lookup type")),
        };
        let mut book = Codebook {
            dim,
            entries,
            has_values: kind != 0,
            table_bits: 0,
            table: Vec::new(),
            long: Vec::new(),
            single: None,
            any: false,
            lookup,
        };
        book.build_tree(&lengths)?;
        if let Lookup::Computed { .. } = book.lookup
            && entries as usize * dim <= MAX_TABLE_VALUES
        {
            let mut values = vec![0f32; entries as usize * dim];
            for (entry, v) in values.chunks_exact_mut(dim).enumerate() {
                book.compute_vector(entry as u32, v);
            }
            book.lookup = Lookup::Table(values);
        }
        Ok(book)
    }

    /// Assigns the codewords (the specification's rule: in entry order, each the lowest free codeword of its
    /// length) and builds the decoding tables. An over-full tree is an error; so is an incomplete one, except a
    /// book of a single entry.
    fn build_tree(&mut self, lengths: &[u8]) -> Result<()> {
        let used = lengths.iter().filter(|&&l| l > 0).count();
        if used == 0 {
            return Ok(());
        }
        self.any = true;
        if used == 1 {
            let entry = lengths.iter().position(|&l| l > 0).unwrap_or(0);
            self.single = Some((entry as u32, lengths[entry] as u32));
            return Ok(());
        }
        // libvorbis's marker algorithm: marker[l] is the next free codeword of length l.
        let mut marker = [0u32; 33];
        let mut codewords = vec![0u32; lengths.len()];
        for (i, &length) in lengths.iter().enumerate() {
            if length == 0 {
                continue;
            }
            let length = length as usize;
            let mut entry = marker[length];
            if length < 32 && entry >> length != 0 {
                return Err(Error::Invalid("codebook overspecified"));
            }
            codewords[i] = entry;
            for j in (1..=length).rev() {
                if marker[j] & 1 != 0 {
                    if j == 1 {
                        marker[1] += 1;
                    } else {
                        marker[j] = marker[j - 1] << 1;
                    }
                    break;
                }
                marker[j] += 1;
            }
            for j in length + 1..33 {
                if marker[j] >> 1 == entry {
                    entry = marker[j];
                    marker[j] = marker[j - 1] << 1;
                } else {
                    break;
                }
            }
        }
        for (i, &m) in marker.iter().enumerate().skip(1) {
            if m & (u32::MAX >> (32 - i)) != 0 {
                return Err(Error::Invalid("codebook underspecified"));
            }
        }
        let max_length = lengths.iter().copied().max().unwrap_or(0) as u32;
        self.table_bits = max_length.min(TABLE_BITS);
        self.table = vec![0; 1 << self.table_bits];
        for (entry, (&length, &code)) in lengths.iter().zip(&codewords).enumerate() {
            let length = length as u32;
            if length == 0 {
                continue;
            }
            if length <= self.table_bits {
                let start = (code << (self.table_bits - length)) as usize;
                let count = 1usize << (self.table_bits - length);
                self.table[start..start + count].fill((entry as u32 + 1) << 6 | length);
            } else {
                self.long.push((code << (32 - length), length as u8, entry as u32));
            }
        }
        self.long.sort_unstable();
        Ok(())
    }

    /// Decodes one entry number; `None` at the end of the packet, for a codeword not in the book, or for a book
    /// with no entries.
    #[inline]
    pub fn decode(&self, r: &mut BitReader) -> Option<u32> {
        if let Some((entry, length)) = self.single {
            if length as usize > r.bits_left() {
                r.set_end();
                return None;
            }
            r.consume(length);
            return Some(entry);
        }
        if !self.any {
            return None;
        }
        let bits = r.peek32().reverse_bits();
        let t = self.table[(bits >> (32 - self.table_bits)) as usize];
        let (entry, length) = if t != 0 {
            ((t >> 6) - 1, t & 63)
        } else {
            let at = self.long.partition_point(|&(code, _, _)| code <= bits);
            let &(code, length, entry) = self.long.get(at.checked_sub(1)?)?;
            if (code ^ bits) >> (32 - length as u32) != 0 {
                return None;
            }
            (entry, length as u32)
        };
        if length as usize > r.bits_left() {
            r.set_end();
            return None;
        }
        r.consume(length);
        Some(entry)
    }

    /// The value vector of `entry` (`dim` values); `scratch` holds it for books without a table.
    #[inline]
    pub fn vector<'a>(&'a self, entry: u32, scratch: &'a mut Vec<f32>) -> &'a [f32] {
        match &self.lookup {
            Lookup::Table(values) => {
                let at = entry as usize * self.dim;
                &values[at..at + self.dim]
            }
            _ => {
                scratch.clear();
                scratch.resize(self.dim, 0.0);
                self.compute_vector(entry, scratch);
                scratch
            }
        }
    }

    /// Computes `entry`'s value vector as libvorbis does (each value in double precision, stored as a float).
    fn compute_vector(&self, entry: u32, out: &mut [f32]) {
        let Lookup::Computed { kind, min, delta, sequence, lookup_values, multiplicands } = &self.lookup else {
            out.fill(0.0);
            return;
        };
        let mut last = 0f32;
        let mut divisor = 1u64;
        for (k, v) in out.iter_mut().enumerate() {
            let index = if *kind == 1 {
                let i = if divisor > entry as u64 { 0 } else { (entry as u64 / divisor) % *lookup_values as u64 };
                divisor = divisor.saturating_mul(*lookup_values as u64);
                i as usize
            } else {
                entry as usize * self.dim + k
            };
            let m = multiplicands.get(index).copied().unwrap_or(0);
            let value = (m as f64 * *delta as f64 + *min as f64 + last as f64) as f32;
            if *sequence {
                last = value;
            }
            *v = value;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lookup1() {
        assert_eq!(lookup1_values(81, 4), 3);
        assert_eq!(lookup1_values(80, 4), 2);
        assert_eq!(lookup1_values(16, 2), 4);
        assert_eq!(lookup1_values(1, 8), 1);
        assert_eq!(lookup1_values(0, 3), 0);
        assert_eq!(lookup1_values(1000, 1), 1000);
        assert_eq!(lookup1_values(3, 60000), 1);
    }

    #[test]
    fn computed_vectors_match_the_definition() {
        // Lookup type 1, 3 values per dimension, sequence: entry 5 = digits (2, 1) from the lowest.
        let book = Codebook {
            dim: 2,
            entries: 9,
            has_values: true,
            table_bits: 0,
            table: Vec::new(),
            long: Vec::new(),
            single: None,
            any: false,
            lookup: Lookup::Computed {
                kind: 1,
                min: -1.0,
                delta: 0.5,
                sequence: true,
                lookup_values: 3,
                multiplicands: vec![0, 1, 4],
            },
        };
        let mut scratch = Vec::new();
        // Value 0: 4 * 0.5 - 1 = 1; value 1: 1 * 0.5 - 1 + 1 = 0.5.
        assert_eq!(book.vector(5, &mut scratch), &[1.0, 0.5]);
        // Lookup type 2 without sequence: entry 1's values are multiplicands 2 and 3.
        let book = Codebook {
            lookup: Lookup::Computed {
                kind: 2,
                min: 0.25,
                delta: 2.0,
                sequence: false,
                lookup_values: 4,
                multiplicands: vec![0, 1, 2, 3],
            },
            ..book
        };
        assert_eq!(book.vector(1, &mut scratch), &[4.25, 6.25]);
    }

    #[test]
    fn float_unpack() {
        // 1.0: mantissa 1 << 20, exponent 788 - 20.
        assert_eq!(float32_unpack((768 << 21) | (1 << 20)), 1.0);
        assert_eq!(float32_unpack(0x8000_0000 | (768 << 21) | (1 << 20)), -1.0);
    }

    #[test]
    fn codewords_follow_the_specification() {
        // The specification's example: lengths 2 4 4 4 4 2 3 3 give 00 0100 0101 0110 0111 10 110 111.
        let mut book = Codebook {
            dim: 1,
            entries: 8,
            has_values: false,
            table_bits: 0,
            table: Vec::new(),
            long: Vec::new(),
            single: None,
            any: false,
            lookup: Lookup::None,
        };
        book.build_tree(&[2, 4, 4, 4, 4, 2, 3, 3]).unwrap();
        // Codewords in reading order; packed least significant bit first.
        let codes = [(0b00, 2), (0b0100, 4), (0b0101, 4), (0b0110, 4), (0b0111, 4), (0b10, 2), (0b110, 3), (0b111, 3)];
        for (entry, &(code, length)) in codes.iter().enumerate() {
            let mut packed = 0u32;
            for i in 0..length {
                packed |= ((code >> (length - 1 - i)) & 1) << i;
            }
            let data = packed.to_le_bytes();
            let mut r = BitReader::new(&data);
            assert_eq!(book.decode(&mut r), Some(entry as u32));
            assert_eq!(r.bits_left(), 32 - length as usize);
        }
        assert!(book.build_tree(&[1, 1, 1]).is_err());
        assert!(book.build_tree(&[1, 2]).is_err());
    }
}
