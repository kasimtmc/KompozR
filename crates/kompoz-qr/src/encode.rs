//! Encoding (ISO/IEC 18004): text or bytes as segments (numeric, alphanumeric, byte; an ECI designator), the
//! smallest version 1–40 they fit at the level asked for (the level raised where it still fits, when asked), the
//! codewords with their Reed–Solomon error correction interleaved, the function patterns, the data placed, and the
//! mask of least penalty (or the one asked for).

use crate::gf;
use crate::tables::{self, size_of};
use std::fmt;

/// How much of a code can be lost and still be read (QR's error correction levels: ISO/IEC 18004's L, M, Q, H; qrose's
/// `QrErrorCorrection`).
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Default, PartialOrd, Ord)]
pub enum QrErrorCorrection {
    /// About 7% of the codewords.
    #[default]
    L,
    /// About 15%.
    M,
    /// About 25%.
    Q,
    /// About 30%.
    H,
}

impl QrErrorCorrection {
    /// The levels from the lowest.
    pub const ALL: [QrErrorCorrection; 4] =
        [QrErrorCorrection::L, QrErrorCorrection::M, QrErrorCorrection::Q, QrErrorCorrection::H];
}

/// One of the eight masks (qrose's `QrMaskPattern`, ISO/IEC 18004's mask pattern references 000–111).
#[allow(non_camel_case_types)]
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum QrMaskPattern {
    /// (x + y) mod 2 = 0
    PATTERN000,
    /// y mod 2 = 0
    PATTERN001,
    /// x mod 3 = 0
    PATTERN010,
    /// (x + y) mod 3 = 0
    PATTERN011,
    /// (y / 2 + x / 3) mod 2 = 0
    PATTERN100,
    /// (x·y) mod 2 + (x·y) mod 3 = 0
    PATTERN101,
    /// ((x·y) mod 2 + (x·y) mod 3) mod 2 = 0
    PATTERN110,
    /// ((x + y) mod 2 + (x·y) mod 3) mod 2 = 0
    PATTERN111,
}

impl QrMaskPattern {
    /// The mask of a reference 0–7.
    pub fn of(reference: u8) -> Option<QrMaskPattern> {
        use QrMaskPattern::*;
        [PATTERN000, PATTERN001, PATTERN010, PATTERN011, PATTERN100, PATTERN101, PATTERN110, PATTERN111]
            .get(reference as usize)
            .copied()
    }

    /// Its reference, 0–7.
    pub fn reference(self) -> u8 {
        self as u8
    }
}

/// Whether mask `mask` inverts the module at column `x`, row `y`.
pub(crate) fn masked(mask: u8, x: usize, y: usize) -> bool {
    match mask {
        0 => (x + y).is_multiple_of(2),
        1 => y.is_multiple_of(2),
        2 => x.is_multiple_of(3),
        3 => (x + y).is_multiple_of(3),
        4 => (x / 3 + y / 2).is_multiple_of(2),
        5 => x * y % 2 + x * y % 3 == 0,
        6 => (x * y % 2 + x * y % 3).is_multiple_of(2),
        _ => ((x + y) % 2 + x * y % 3).is_multiple_of(2),
    }
}

/// How a segment's characters are coded.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum QrMode {
    /// Digits, three in 10 bits.
    Numeric,
    /// Digits, the capitals A–Z and ` $%*+-./:`, two in 11 bits.
    Alphanumeric,
    /// Bytes, 8 bits each (text as UTF-8).
    Byte,
    /// Shift JIS's double-byte characters, 13 bits each (read, not written).
    Kanji,
    /// An extended channel interpretation's designator: how the bytes after it are read (26: UTF-8).
    Eci,
}

impl QrMode {
    /// Its 4-bit indicator.
    pub(crate) fn indicator(self) -> u32 {
        match self {
            QrMode::Numeric => 0b0001,
            QrMode::Alphanumeric => 0b0010,
            QrMode::Byte => 0b0100,
            QrMode::Kanji => 0b1000,
            QrMode::Eci => 0b0111,
        }
    }

    /// The character count's lengths in versions 1–9, 10–26, 27–40.
    pub(crate) fn count_lengths(self) -> [u8; 3] {
        match self {
            QrMode::Numeric => [10, 12, 14],
            QrMode::Alphanumeric => [9, 11, 13],
            QrMode::Byte => [8, 16, 16],
            QrMode::Kanji => [8, 10, 12],
            QrMode::Eci => [0, 0, 0],
        }
    }
}

/// The alphanumeric mode's characters, by their values.
pub(crate) const ALPHANUMERIC: &[u8; 45] = b"0123456789ABCDEFGHIJKLMNOPQRSTUVWXYZ $%*+-./:";

/// Bits, appended most significant first.
#[derive(Clone, Default, PartialEq, Eq, Debug)]
struct Bits(Vec<bool>);

impl Bits {
    fn push(&mut self, value: u32, len: usize) {
        for i in (0..len).rev() {
            self.0.push((value >> i) & 1 != 0);
        }
    }
}

/// A run of text coded one way (ISO/IEC 18004's segment): its mode, its characters' count and their bits.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct QrSegment {
    mode: QrMode,
    count: usize,
    bits: Bits,
}

impl QrSegment {
    /// Digits (`None` if `digits` has anything else).
    pub fn numeric(digits: &str) -> Option<QrSegment> {
        if !digits.bytes().all(|b| b.is_ascii_digit()) {
            return None;
        }
        let mut bits = Bits::default();
        for chunk in digits.as_bytes().chunks(3) {
            let value = chunk.iter().fold(0u32, |v, &d| v * 10 + (d - b'0') as u32);
            bits.push(value, chunk.len() * 3 + 1);
        }
        Some(QrSegment { mode: QrMode::Numeric, count: digits.len(), bits })
    }

    /// Alphanumeric text (`None` if `text` has a character the mode hasn't).
    pub fn alphanumeric(text: &str) -> Option<QrSegment> {
        let values: Option<Vec<u32>> =
            text.bytes().map(|b| ALPHANUMERIC.iter().position(|&c| c == b).map(|p| p as u32)).collect();
        let values = values?;
        let mut bits = Bits::default();
        for pair in values.chunks(2) {
            match pair {
                [a, b] => bits.push(a * 45 + b, 11),
                [a] => bits.push(*a, 6),
                _ => {}
            }
        }
        Some(QrSegment { mode: QrMode::Alphanumeric, count: text.len(), bits })
    }

    /// Bytes.
    pub fn bytes(data: &[u8]) -> QrSegment {
        let mut bits = Bits::default();
        for &b in data {
            bits.push(b as u32, 8);
        }
        QrSegment { mode: QrMode::Byte, count: data.len(), bits }
    }

    /// An ECI designator (0–999999): what the byte segments after it are (26: UTF-8, 3: ISO 8859-1).
    pub fn eci(designator: u32) -> Option<QrSegment> {
        let mut bits = Bits::default();
        match designator {
            0..=0x7F => bits.push(designator, 8),
            0x80..=0x3FFF => bits.push(0b10 << 14 | designator, 16),
            0x4000..=999_999 => bits.push(0b110 << 21 | designator, 24),
            _ => return None,
        }
        Some(QrSegment { mode: QrMode::Eci, count: 0, bits })
    }

    /// Text in the fewest bits one segment takes: numeric if it is digits, alphanumeric if it is that mode's
    /// characters, else its UTF-8 bytes (no segments for no text).
    pub fn of_text(text: &str) -> Vec<QrSegment> {
        if text.is_empty() {
            return Vec::new();
        }
        let segment = QrSegment::numeric(text)
            .or_else(|| QrSegment::alphanumeric(text))
            .unwrap_or_else(|| QrSegment::bytes(text.as_bytes()));
        vec![segment]
    }

    /// Its mode.
    pub fn mode(&self) -> QrMode {
        self.mode
    }

    /// Its bits in a version (indicator, count and data), none where its count doesn't fit the version's count.
    fn bits_in(&self, version: u8) -> Option<usize> {
        let count_len = tables::count_bits(self.mode.count_lengths(), version);
        if self.mode != QrMode::Eci && self.count >= 1 << count_len {
            return None;
        }
        Some(4 + count_len + self.bits.0.len())
    }
}

/// Why text couldn't be encoded.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum QrEncodeError {
    /// It is longer than the largest version (or the versions allowed) holds at the level.
    DataTooLong,
}

impl fmt::Display for QrEncodeError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("kompoz: the data is too long for a QR code")
    }
}

impl std::error::Error for QrEncodeError {}

/// A QR code's modules (qrose's `Matrix2D` of a QR encoder): a square `size` modules a side, dark or light, without
/// its quiet zone.
#[derive(Clone, PartialEq, Eq, Hash)]
pub struct QrCode {
    version: u8,
    size: usize,
    error_correction: QrErrorCorrection,
    mask: u8,
    modules: Vec<bool>,
}

impl fmt::Debug for QrCode {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        writeln!(f, "QrCode(version={}, {:?}, mask={})", self.version, self.error_correction, self.mask)?;
        for y in 0..self.size {
            let row: String = (0..self.size).map(|x| if self.get(x, y) { '#' } else { '.' }).collect();
            writeln!(f, "{row}")?;
        }
        Ok(())
    }
}

impl QrCode {
    /// `text` in the smallest version it fits at `error_correction` (raised while it still fits), its mask the one of
    /// least penalty.
    pub fn encode_text(text: &str, error_correction: QrErrorCorrection) -> Result<QrCode, QrEncodeError> {
        QrCode::encode_segments(&QrSegment::of_text(text), error_correction, 1, 40, None, true)
    }

    /// Bytes, as [`encode_text`](QrCode::encode_text) does text.
    pub fn encode_bytes(data: &[u8], error_correction: QrErrorCorrection) -> Result<QrCode, QrEncodeError> {
        QrCode::encode_segments(&[QrSegment::bytes(data)], error_correction, 1, 40, None, true)
    }

    /// Segments in the smallest version from `min_version` to `max_version` (1–40) they fit at `error_correction`
    /// (raised while they still fit, if `boost_error_correction`), masked with `mask` (none: the one of least
    /// penalty).
    pub fn encode_segments(
        segments: &[QrSegment],
        error_correction: QrErrorCorrection,
        min_version: u8,
        max_version: u8,
        mask: Option<QrMaskPattern>,
        boost_error_correction: bool,
    ) -> Result<QrCode, QrEncodeError> {
        let (min_version, max_version) = (min_version.clamp(1, 40), max_version.clamp(1, 40));
        let used = |version: u8| -> Option<usize> { segments.iter().map(|s| s.bits_in(version)).sum() };
        let mut version = min_version;
        let data_bits = loop {
            if let Some(bits) = used(version)
                && bits <= tables::data_codewords(version, error_correction) * 8
            {
                break bits;
            }
            if version >= max_version {
                return Err(QrEncodeError::DataTooLong);
            }
            version += 1;
        };
        let mut ecl = error_correction;
        if boost_error_correction {
            for higher in QrErrorCorrection::ALL {
                if higher > ecl && data_bits <= tables::data_codewords(version, higher) * 8 {
                    ecl = higher;
                }
            }
        }
        let data = data_codewords_of(segments, version, ecl);
        let codewords = interleave(&data, version, ecl);
        Ok(QrCode::of_codewords(version, ecl, &codewords, mask.map(QrMaskPattern::reference)))
    }

    /// The code of a version and level with these codewords (data and error correction, interleaved), masked with
    /// `mask` (none: the one of least penalty).
    fn of_codewords(version: u8, ecl: QrErrorCorrection, codewords: &[u8], mask: Option<u8>) -> QrCode {
        let size = size_of(version);
        let mut code = QrCode { version, size, error_correction: ecl, mask: 0, modules: vec![false; size * size] };
        let function = function_modules(version);
        code.draw_function_patterns();
        // The codewords, two columns at a time from the right, up and down in turn, skipping the timing column.
        let mut i = 0;
        for (x, y) in data_order(size) {
            if function[y * size + x] {
                continue;
            }
            let bit = i < codewords.len() * 8 && (codewords[i / 8] >> (7 - i % 8)) & 1 != 0;
            code.modules[y * size + x] = bit;
            i += 1;
        }
        let chosen = mask.unwrap_or_else(|| {
            (0..8u8)
                .min_by_key(|&m| {
                    let mut trial = code.clone();
                    trial.apply_mask(m, &function);
                    trial.draw_format(m);
                    trial.penalty()
                })
                .unwrap_or(0)
        });
        code.apply_mask(chosen, &function);
        code.draw_format(chosen);
        code.mask = chosen;
        code
    }

    /// Its version, 1–40.
    pub fn version(&self) -> u8 {
        self.version
    }

    /// Its side, modules (21 to 177).
    pub fn size(&self) -> usize {
        self.size
    }

    /// Its error correction level.
    pub fn error_correction(&self) -> QrErrorCorrection {
        self.error_correction
    }

    /// Its mask.
    pub fn mask(&self) -> QrMaskPattern {
        QrMaskPattern::of(self.mask).unwrap_or(QrMaskPattern::PATTERN000)
    }

    /// Whether the module at column `x`, row `y` is dark (outside it: light, as its quiet zone is).
    pub fn get(&self, x: usize, y: usize) -> bool {
        x < self.size && y < self.size && self.modules[y * self.size + x]
    }

    fn set(&mut self, x: usize, y: usize, dark: bool) {
        self.modules[y * self.size + x] = dark;
    }

    fn apply_mask(&mut self, mask: u8, function: &[bool]) {
        for y in 0..self.size {
            for x in 0..self.size {
                if !function[y * self.size + x] && masked(mask, x, y) {
                    self.modules[y * self.size + x] ^= true;
                }
            }
        }
    }

    /// The finders and their separators, the timing patterns, the alignment patterns, the dark module and the
    /// version information.
    fn draw_function_patterns(&mut self) {
        let size = self.size;
        for i in 0..size {
            self.set(6, i, i % 2 == 0);
            self.set(i, 6, i % 2 == 0);
        }
        for (cx, cy) in [(3, 3), (size - 4, 3), (3, size - 4)] {
            for dy in -4i32..=4 {
                for dx in -4i32..=4 {
                    let (x, y) = (cx as i32 + dx, cy as i32 + dy);
                    if (0..size as i32).contains(&x) && (0..size as i32).contains(&y) {
                        let d = dx.abs().max(dy.abs());
                        self.set(x as usize, y as usize, d != 2 && d != 4);
                    }
                }
            }
        }
        let positions = tables::alignment_positions(self.version);
        let n = positions.len();
        for (i, &ax) in positions.iter().enumerate() {
            for (j, &ay) in positions.iter().enumerate() {
                if (i == 0 && j == 0) || (i == 0 && j == n - 1) || (i == n - 1 && j == 0) {
                    continue; // (over a finder)
                }
                for dy in -2i32..=2 {
                    for dx in -2i32..=2 {
                        let d = dx.abs().max(dy.abs());
                        self.set((ax as i32 + dx) as usize, (ay as i32 + dy) as usize, d != 1);
                    }
                }
            }
        }
        if self.version >= 7 {
            let bits = tables::version_info(self.version);
            for i in 0..18 {
                let bit = (bits >> i) & 1 != 0;
                let (a, b) = (size - 11 + i % 3, i / 3);
                self.set(a, b, bit);
                self.set(b, a, bit);
            }
        }
        self.draw_format(0);
    }

    /// The format information's two copies (and the dark module).
    fn draw_format(&mut self, mask: u8) {
        let bits = tables::format_info(self.error_correction, mask);
        let size = self.size;
        for (i, (x, y)) in format_positions_a().into_iter().enumerate() {
            self.set(x, y, (bits >> i) & 1 != 0);
        }
        for (i, (x, y)) in format_positions_b(size).into_iter().enumerate() {
            self.set(x, y, (bits >> i) & 1 != 0);
        }
        self.set(8, size - 8, true);
    }

    /// ISO/IEC 18004's penalty of the masked symbol (its section 7.8.3): runs of five and more, 2×2 blocks, finder-like
    /// patterns with four light modules beside them, the dark modules' share far from half.
    fn penalty(&self) -> u32 {
        let size = self.size;
        let mut penalty = 0u32;
        let line = |i: usize, horizontal: bool| -> Vec<bool> {
            (0..size).map(|j| if horizontal { self.get(j, i) } else { self.get(i, j) }).collect()
        };
        for i in 0..size {
            for horizontal in [true, false] {
                let l = line(i, horizontal);
                // N1: runs.
                let mut run = 1;
                for j in 1..=size {
                    if j < size && l[j] == l[j - 1] {
                        run += 1;
                        continue;
                    }
                    if run >= 5 {
                        penalty += 3 + (run - 5) as u32;
                    }
                    run = 1;
                }
                // N3: 1:1:3:1:1 with four light modules before or after (outside the symbol: light).
                let at = |k: i32| k >= 0 && (k as usize) < size && l[k as usize];
                for start in -4i32..size as i32 {
                    let pattern = [true, false, true, true, true, false, true];
                    let core = (0..7).all(|k| at(start + k) == pattern[k as usize]);
                    if !core {
                        continue;
                    }
                    let before = (1..=4).all(|k| !at(start - k));
                    let after = (7..11).all(|k| !at(start + k));
                    penalty += 40 * (before as u32 + after as u32);
                }
            }
        }
        // N2: 2×2 blocks of one color.
        for y in 0..size - 1 {
            for x in 0..size - 1 {
                let c = self.get(x, y);
                if c == self.get(x + 1, y) && c == self.get(x, y + 1) && c == self.get(x + 1, y + 1) {
                    penalty += 3;
                }
            }
        }
        // N4: 10 for each 5% the dark share is from 50%.
        let dark = self.modules.iter().filter(|&&m| m).count() as u32;
        let total = (size * size) as u32;
        let k = (dark * 20).abs_diff(total * 10).div_ceil(total) - 1;
        penalty + k * 10
    }
}

/// The places of the format information's first copy (around the top left finder), its bit 0 first, as (x, y).
pub(crate) fn format_positions_a() -> [(usize, usize); 15] {
    let mut out = [(0, 0); 15];
    for (i, o) in out.iter_mut().enumerate() {
        *o = match i {
            0..=5 => (8, i),
            6 => (8, 7),
            7 => (8, 8),
            8 => (7, 8),
            _ => (14 - i, 8),
        };
    }
    out
}

/// The places of its second copy (beside the top right and bottom left finders).
pub(crate) fn format_positions_b(size: usize) -> [(usize, usize); 15] {
    let mut out = [(0, 0); 15];
    for (i, o) in out.iter_mut().enumerate() {
        *o = if i < 8 { (size - 1 - i, 8) } else { (8, size - 15 + i) };
    }
    out
}

/// Which modules of a version are function patterns (or format and version information), row by row.
pub(crate) fn function_modules(version: u8) -> Vec<bool> {
    let size = size_of(version);
    let mut f = vec![false; size * size];
    let mut mark = |x: usize, y: usize| f[y * size + x] = true;
    for i in 0..size {
        mark(6, i);
        mark(i, 6);
    }
    // The finders, their separators and the format information around them.
    for y in 0..9 {
        for x in 0..9 {
            mark(x, y);
        }
    }
    for y in 0..9 {
        for x in size - 8..size {
            mark(x, y);
        }
    }
    for y in size - 8..size {
        for x in 0..9 {
            mark(x, y);
        }
    }
    let positions = tables::alignment_positions(version);
    let n = positions.len();
    for (i, &ax) in positions.iter().enumerate() {
        for (j, &ay) in positions.iter().enumerate() {
            if (i == 0 && j == 0) || (i == 0 && j == n - 1) || (i == n - 1 && j == 0) {
                continue;
            }
            for y in ay - 2..=ay + 2 {
                for x in ax - 2..=ax + 2 {
                    mark(x, y);
                }
            }
        }
    }
    if version >= 7 {
        for i in 0..6 {
            for j in size - 11..size - 8 {
                mark(i, j);
                mark(j, i);
            }
        }
    }
    f
}

/// The modules in the order the codewords fill them: column pairs from the right, upwards then downwards in turn,
/// right before left, the timing column skipped (function patterns included: the caller skips those).
pub(crate) fn data_order(size: usize) -> impl Iterator<Item = (usize, usize)> {
    let mut out = Vec::with_capacity(size * size);
    let mut right = size as i32 - 1;
    while right >= 1 {
        if right == 6 {
            right = 5;
        }
        let upward = ((right + 1) & 2) == 0;
        for vert in 0..size {
            let y = if upward { size - 1 - vert } else { vert };
            for j in 0..2 {
                out.push(((right - j) as usize, y));
            }
        }
        right -= 2;
    }
    out.into_iter()
}

/// The data codewords of segments in a version at a level: their bits, the terminator, padded to a byte, then the
/// pad codewords (0xEC, 0x11 in turn).
pub(crate) fn data_codewords_of(segments: &[QrSegment], version: u8, ecl: QrErrorCorrection) -> Vec<u8> {
    let mut bits = Bits::default();
    for s in segments {
        bits.push(s.mode.indicator(), 4);
        bits.push(s.count as u32, tables::count_bits(s.mode.count_lengths(), version));
        bits.0.extend_from_slice(&s.bits.0);
    }
    let capacity = tables::data_codewords(version, ecl) * 8;
    let terminator = capacity.saturating_sub(bits.0.len()).min(4);
    bits.push(0, terminator);
    bits.push(0, (8 - bits.0.len() % 8) % 8);
    let mut data: Vec<u8> =
        bits.0.chunks(8).map(|byte| byte.iter().fold(0u8, |b, &bit| (b << 1) | bit as u8)).collect();
    for pad in [0xECu8, 0x11].into_iter().cycle() {
        if data.len() * 8 >= capacity {
            break;
        }
        data.push(pad);
    }
    data
}

/// The data codewords split into their blocks, each given its error correction, and interleaved: the blocks' first
/// data codewords, their seconds …, then their error correction codewords the same way.
pub(crate) fn interleave(data: &[u8], version: u8, ecl: QrErrorCorrection) -> Vec<u8> {
    let (ecc_len, _) = tables::blocks(version, ecl);
    let lengths = tables::block_lengths(version, ecl);
    let mut blocks = Vec::with_capacity(lengths.len());
    let mut at = 0;
    for len in &lengths {
        let block = &data[at..at + len];
        at += len;
        blocks.push((block.to_vec(), gf::ecc(block, ecc_len)));
    }
    let longest = lengths.iter().copied().max().unwrap_or(0);
    let mut out = Vec::with_capacity(tables::total_codewords(version));
    for i in 0..longest {
        for (d, _) in &blocks {
            if let Some(&b) = d.get(i) {
                out.push(b);
            }
        }
    }
    for i in 0..ecc_len {
        for (_, e) in &blocks {
            out.push(e[i]);
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    /// ISO/IEC 18004's annex I: "01234567" as 1-M, its data and error correction codewords, and its format
    /// information as annex C has it for M and mask 010.
    #[test]
    fn the_standards_example() {
        let segments = QrSegment::of_text("01234567");
        assert_eq!(segments[0].mode(), QrMode::Numeric);
        let data = [0x10, 0x20, 0x0C, 0x56, 0x61, 0x80, 0xEC, 0x11, 0xEC, 0x11, 0xEC, 0x11, 0xEC, 0x11, 0xEC, 0x11];
        assert_eq!(data_codewords_of(&segments, 1, QrErrorCorrection::M), data);
        assert_eq!(gf::ecc(&data, 10), [0xA5, 0x24, 0xD4, 0xC1, 0xED, 0x36, 0xC7, 0x87, 0x2C, 0x55]);
        let mask = Some(QrMaskPattern::PATTERN010);
        let code = QrCode::encode_segments(&segments, QrErrorCorrection::M, 1, 40, mask, false).unwrap();
        assert_eq!(code.version(), 1);
        assert_eq!(code.error_correction(), QrErrorCorrection::M);
        assert_eq!(code.mask(), QrMaskPattern::PATTERN010);
        let read = |positions: [(usize, usize); 15]| {
            positions.iter().enumerate().fold(0u32, |v, (i, &(x, y))| v | (code.get(x, y) as u32) << i)
        };
        assert_eq!(read(format_positions_a()), 0b101111001111100);
        assert_eq!(read(format_positions_b(21)), 0b101111001111100);
    }

    /// "HELLO WORLD" as 1-M (the alphanumeric mode's usual example), its data and error correction codewords.
    #[test]
    fn hello_world_1m() {
        let segments = QrSegment::of_text("HELLO WORLD");
        assert_eq!(segments[0].mode(), QrMode::Alphanumeric);
        let data = [0x20, 0x5B, 0x0B, 0x78, 0xD1, 0x72, 0xDC, 0x4D, 0x43, 0x40, 0xEC, 0x11, 0xEC, 0x11, 0xEC, 0x11];
        assert_eq!(data_codewords_of(&segments, 1, QrErrorCorrection::M), data);
        assert_eq!(gf::ecc(&data, 10), [0xC4, 0x23, 0x27, 0x77, 0xEB, 0xD7, 0xE7, 0xE2, 0x5D, 0x17]);
    }

    #[test]
    fn capacities_and_boosting() {
        // Version 40-L holds 2953 bytes, 7089 digits, 4296 alphanumeric characters.
        assert!(QrCode::encode_bytes(&[0x41; 2953], QrErrorCorrection::L).is_ok());
        assert_eq!(QrCode::encode_bytes(&[0x41; 2954], QrErrorCorrection::L), Err(QrEncodeError::DataTooLong));
        assert_eq!(QrCode::encode_text(&"7".repeat(7089), QrErrorCorrection::L).unwrap().version(), 40);
        assert!(QrCode::encode_text(&"7".repeat(7090), QrErrorCorrection::L).is_err());
        assert_eq!(QrCode::encode_text(&"A".repeat(4296), QrErrorCorrection::L).unwrap().version(), 40);
        // Version 1-H holds 17 digits.
        assert_eq!(QrCode::encode_text(&"1".repeat(17), QrErrorCorrection::H).unwrap().version(), 1);
        assert_eq!(QrCode::encode_text(&"1".repeat(18), QrErrorCorrection::H).unwrap().version(), 2);
        // A short text in version 1, raised as far as it still fits.
        let code = QrCode::encode_text("A", QrErrorCorrection::L).unwrap();
        assert_eq!((code.version(), code.error_correction()), (1, QrErrorCorrection::H));
    }

    #[test]
    fn eci_designators_take_one_to_three_bytes() {
        assert_eq!(QrSegment::eci(26).unwrap().bits.0.len(), 8);
        assert_eq!(QrSegment::eci(1000).unwrap().bits.0.len(), 16);
        assert_eq!(QrSegment::eci(100_000).unwrap().bits.0.len(), 24);
        assert!(QrSegment::eci(1_000_000).is_none());
    }
}
