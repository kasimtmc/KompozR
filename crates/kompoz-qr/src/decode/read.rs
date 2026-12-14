//! A code's modules read: its format information (the nearest of the 32 codes, either copy), its version (from its
//! side, and from its version information from version 7 on), the mask taken off, the codewords in their blocks, each
//! block's errors corrected, and the data's segments read (numeric, alphanumeric, byte, kanji, ECI; structured append
//! and FNC1 passed over).

use crate::encode::{ALPHANUMERIC, data_order, format_positions_a, format_positions_b, function_modules, masked};
use crate::tables::{self, size_of};
use crate::{QrErrorCorrection, gf};

/// What a code holds.
#[derive(Clone, PartialEq, Eq, Debug)]
pub(crate) struct Read {
    pub text: String,
    pub bytes: Vec<u8>,
    pub version: u8,
    pub error_correction: QrErrorCorrection,
    /// The codewords corrected.
    pub corrected: usize,
    /// Whether the code was read mirrored.
    pub mirrored: bool,
}

/// Why modules couldn't be read.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum ReadError {
    /// Its version information says another version: the side it should have been sampled at.
    Side(usize),
    /// Neither copy of its format information is near a code.
    Format,
    /// More errors than its error correction can correct.
    Errors,
    /// Its data doesn't read as segments.
    Data,
}

fn hamming(a: u32, b: u32) -> u32 {
    (a ^ b).count_ones()
}

/// Modules of a side, row by row.
struct Modules<'a> {
    size: usize,
    bits: &'a [bool],
    mirrored: bool,
}

impl Modules<'_> {
    fn get(&self, x: usize, y: usize) -> bool {
        let (x, y) = if self.mirrored { (y, x) } else { (x, y) };
        self.bits[y * self.size + x]
    }
}

/// Reads `size` × `size` modules (row by row), as they are or else mirrored.
pub(crate) fn read(size: usize, bits: &[bool]) -> Result<Read, ReadError> {
    let first = read_as(&Modules { size, bits, mirrored: false });
    match first {
        Ok(r) => Ok(r),
        Err(ReadError::Side(s)) => Err(ReadError::Side(s)),
        Err(e) => read_as(&Modules { size, bits, mirrored: true }).map_err(|_| e),
    }
}

fn read_as(m: &Modules) -> Result<Read, ReadError> {
    let size = m.size;
    if size < 21 || !(size - 17).is_multiple_of(4) || size > 177 {
        return Err(ReadError::Format);
    }
    // The format information: the nearest code to either copy.
    let copy = |positions: [(usize, usize); 15]| {
        positions.iter().enumerate().fold(0u32, |v, (i, &(x, y))| v | (m.get(x, y) as u32) << i)
    };
    let (a, b) = (copy(format_positions_a()), copy(format_positions_b(size)));
    let mut best = (u32::MAX, QrErrorCorrection::L, 0u8);
    for ecl in QrErrorCorrection::ALL {
        for mask in 0..8u8 {
            let code = tables::format_info(ecl, mask);
            let d = hamming(code, a).min(hamming(code, b));
            if d < best.0 {
                best = (d, ecl, mask);
            }
        }
    }
    let (distance, ecl, mask) = best;
    if distance > 3 {
        return Err(ReadError::Format);
    }
    // The version: by the side, and by the version information from 7 on.
    let mut version = ((size - 17) / 4) as u8;
    if version >= 7 {
        let mut copies = [0u32; 2];
        for i in 0..18 {
            let (p, q) = (size - 11 + i % 3, i / 3);
            copies[0] |= (m.get(p, q) as u32) << i;
            copies[1] |= (m.get(q, p) as u32) << i;
        }
        let found = (7..=40u8)
            .map(|v| (copies.iter().map(|&c| hamming(c, tables::version_info(v))).min().unwrap_or(99), v))
            .min();
        if let Some((d, v)) = found
            && d <= 3
        {
            if v != version {
                return Err(ReadError::Side(size_of(v)));
            }
            version = v;
        }
    }
    // The codewords, the mask taken off.
    let function = function_modules(version);
    let total = tables::total_codewords(version);
    let mut codewords = vec![0u8; total];
    let mut i = 0;
    for (x, y) in data_order(size) {
        if function[y * size + x] {
            continue;
        }
        if i < total * 8 && (m.get(x, y) ^ masked(mask, x, y)) {
            codewords[i / 8] |= 0x80 >> (i % 8);
        }
        i += 1;
    }
    // Into their blocks, each corrected.
    let (ecc_len, _) = tables::blocks(version, ecl);
    let lengths = tables::block_lengths(version, ecl);
    let mut blocks: Vec<Vec<u8>> = lengths.iter().map(|&l| Vec::with_capacity(l + ecc_len)).collect();
    let mut at = 0;
    let longest = lengths.iter().copied().max().unwrap_or(0);
    for k in 0..longest {
        for (b, &l) in blocks.iter_mut().zip(&lengths) {
            if k < l {
                b.push(codewords[at]);
                at += 1;
            }
        }
    }
    for _ in 0..ecc_len {
        for b in blocks.iter_mut() {
            b.push(codewords[at]);
            at += 1;
        }
    }
    let mut data = Vec::with_capacity(tables::data_codewords(version, ecl));
    let mut corrected = 0;
    for (b, &l) in blocks.iter_mut().zip(&lengths) {
        corrected += gf::correct(b, ecc_len).ok_or(ReadError::Errors)?;
        data.extend_from_slice(&b[..l]);
    }
    let (text, bytes) = segments(&data, version).ok_or(ReadError::Data)?;
    Ok(Read { text, bytes, version, error_correction: ecl, corrected, mirrored: m.mirrored })
}

/// Bits read most significant first.
struct BitReader<'a> {
    data: &'a [u8],
    at: usize,
}

impl BitReader<'_> {
    fn left(&self) -> usize {
        self.data.len() * 8 - self.at
    }

    fn read(&mut self, n: usize) -> Option<u32> {
        if n > self.left() {
            return None;
        }
        let mut v = 0u32;
        for _ in 0..n {
            v = (v << 1) | ((self.data[self.at / 8] >> (7 - self.at % 8)) & 1) as u32;
            self.at += 1;
        }
        Some(v)
    }
}

/// How bytes after an ECI designator are read.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Charset {
    /// None said: UTF-8 if they are, else ISO 8859-1 (what codes in the wild mean).
    Guess,
    Utf8,
    Latin1,
    Utf16Be,
    Ascii,
}

fn charset_of_eci(eci: u32) -> Charset {
    match eci {
        1 | 3 => Charset::Latin1,
        25 => Charset::Utf16Be,
        26 => Charset::Utf8,
        27 | 170 => Charset::Ascii,
        _ => Charset::Guess,
    }
}

fn text_of(bytes: &[u8], charset: Charset) -> String {
    match charset {
        Charset::Utf8 => String::from_utf8_lossy(bytes).into_owned(),
        Charset::Latin1 => bytes.iter().map(|&b| b as char).collect(),
        Charset::Ascii => bytes.iter().map(|&b| if b < 0x80 { b as char } else { '\u{FFFD}' }).collect(),
        Charset::Utf16Be => {
            let units: Vec<u16> =
                bytes.chunks(2).map(|c| u16::from_be_bytes([c[0], *c.get(1).unwrap_or(&0)])).collect();
            String::from_utf16_lossy(&units)
        }
        Charset::Guess => match std::str::from_utf8(bytes) {
            Ok(s) => s.to_owned(),
            Err(_) => bytes.iter().map(|&b| b as char).collect(),
        },
    }
}

/// The data codewords' segments: the text and the bytes they hold (digits and alphanumeric characters as ASCII).
fn segments(data: &[u8], version: u8) -> Option<(String, Vec<u8>)> {
    let mut r = BitReader { data, at: 0 };
    let mut text = String::new();
    let mut bytes = Vec::new();
    let mut charset = Charset::Guess;
    // The byte segments' run in one charset, read as text once the charset changes or the data ends.
    let mut pending: Vec<u8> = Vec::new();
    let flush = |pending: &mut Vec<u8>, text: &mut String, charset: Charset| {
        if !pending.is_empty() {
            text.push_str(&text_of(pending, charset));
            pending.clear();
        }
    };
    while r.left() >= 4 {
        let mode = r.read(4)?;
        match mode {
            0b0000 => break,
            0b0001 => {
                flush(&mut pending, &mut text, charset);
                let mut n = r.read(tables::count_bits([10, 12, 14], version))? as usize;
                while n > 0 {
                    let (digits, bits) = match n {
                        1 => (1, 4),
                        2 => (2, 7),
                        _ => (3, 10),
                    };
                    let v = r.read(bits)?;
                    if v >= 10u32.pow(digits) {
                        return None;
                    }
                    let s = format!("{:0width$}", v, width = digits as usize);
                    text.push_str(&s);
                    bytes.extend_from_slice(s.as_bytes());
                    n -= digits as usize;
                }
            }
            0b0010 => {
                flush(&mut pending, &mut text, charset);
                let mut n = r.read(tables::count_bits([9, 11, 13], version))? as usize;
                while n > 0 {
                    let pair: Vec<u8> = if n >= 2 {
                        let v = r.read(11)? as usize;
                        if v >= 45 * 45 {
                            return None;
                        }
                        n -= 2;
                        vec![ALPHANUMERIC[v / 45], ALPHANUMERIC[v % 45]]
                    } else {
                        let v = r.read(6)? as usize;
                        n -= 1;
                        vec![*ALPHANUMERIC.get(v)?]
                    };
                    text.extend(pair.iter().map(|&c| c as char));
                    bytes.extend_from_slice(&pair);
                }
            }
            0b0100 => {
                let n = r.read(tables::count_bits([8, 16, 16], version))? as usize;
                for _ in 0..n {
                    let b = r.read(8)? as u8;
                    pending.push(b);
                    bytes.push(b);
                }
            }
            0b1000 => {
                // Shift JIS's double-byte characters: their bytes kept, their text unknown here.
                flush(&mut pending, &mut text, charset);
                let n = r.read(tables::count_bits([8, 10, 12], version))? as usize;
                for _ in 0..n {
                    let v = r.read(13)?;
                    let packed = ((v / 0xC0) << 8) | (v % 0xC0);
                    let sjis = if packed < 0x1F00 { packed + 0x8140 } else { packed + 0xC140 };
                    bytes.extend_from_slice(&[(sjis >> 8) as u8, sjis as u8]);
                    text.push('\u{FFFD}');
                }
            }
            0b0111 => {
                flush(&mut pending, &mut text, charset);
                let first = r.read(8)?;
                let eci = if first & 0x80 == 0 {
                    first
                } else if first & 0xC0 == 0x80 {
                    ((first & 0x3F) << 8) | r.read(8)?
                } else if first & 0xE0 == 0xC0 {
                    ((first & 0x1F) << 16) | r.read(16)?
                } else {
                    return None;
                };
                charset = charset_of_eci(eci);
            }
            0b0011 => {
                // Structured append: the symbol's place in a sequence and the parity; the data follows.
                r.read(16)?;
            }
            0b0101 => {}
            0b1001 => {
                r.read(8)?;
            }
            _ => return None,
        }
    }
    flush(&mut pending, &mut text, charset);
    Some((text, bytes))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::encode::{QrCode, QrSegment};

    fn modules(code: &QrCode) -> Vec<bool> {
        (0..code.size()).flat_map(|y| (0..code.size()).map(move |x| code.get(x, y))).collect()
    }

    #[test]
    fn every_version_and_level_reads_back() {
        for version in 1..=40u8 {
            for ecl in QrErrorCorrection::ALL {
                let capacity = tables::data_codewords(version, ecl) - 3;
                let text: String = (0..capacity.min(120)).map(|i| (b'a' + (i * 7 % 26) as u8) as char).collect();
                let code =
                    QrCode::encode_segments(&QrSegment::of_text(&text), ecl, version, version, None, false).unwrap();
                let r = read(code.size(), &modules(&code)).unwrap();
                assert_eq!((r.text.as_str(), r.version, r.error_correction), (text.as_str(), version, ecl));
            }
        }
    }

    #[test]
    fn errors_are_corrected_and_mirrors_read() {
        let code = QrCode::encode_text("https://kompozr.dev/qr?x=1", QrErrorCorrection::H).unwrap();
        let mut bits = modules(&code);
        let size = code.size();
        // A blot in the middle (a logo's place): 5×5 modules.
        for y in size / 2 - 2..=size / 2 + 2 {
            for x in size / 2 - 2..=size / 2 + 2 {
                bits[y * size + x] = !bits[y * size + x];
            }
        }
        let r = read(size, &bits).unwrap();
        assert_eq!(r.text, "https://kompozr.dev/qr?x=1");
        assert!(r.corrected > 0);
        let mirrored: Vec<bool> =
            (0..size).flat_map(|y| (0..size).map(move |x| (x, y))).map(|(x, y)| bits[x * size + y]).collect();
        let r = read(size, &mirrored).unwrap();
        assert!(r.mirrored);
        assert_eq!(r.text, "https://kompozr.dev/qr?x=1");
    }

    #[test]
    fn segments_of_every_mode() {
        let mut segs = vec![QrSegment::eci(26).unwrap(), QrSegment::bytes("Ağ ".as_bytes())];
        segs.extend(QrSegment::of_text("12345"));
        segs.extend(QrSegment::of_text("AB-C"));
        let code = QrCode::encode_segments(&segs, QrErrorCorrection::M, 1, 40, None, false).unwrap();
        let r = read(code.size(), &modules(&code)).unwrap();
        assert_eq!(r.text, "Ağ 12345AB-C");
        // Latin-1 bytes without an ECI read as Latin-1 (they aren't UTF-8).
        let code = QrCode::encode_bytes(&[0x63, 0x61, 0x66, 0xE9], QrErrorCorrection::L).unwrap();
        assert_eq!(read(code.size(), &modules(&code)).unwrap().text, "café");
    }
}
