//! What ISO/IEC 18004 tabulates of each version and error correction level: the error correction codewords of a
//! block and the number of blocks (its table 9), the alignment patterns' places, the modules that carry data, the
//! format and version information's codes and the character counts' lengths.

use crate::QrErrorCorrection;

/// The error correction codewords of each block, by level (L, M, Q, H) and version (index 0 unused).
const ECC_PER_BLOCK: [[u8; 41]; 4] = [
    [
        0, 7, 10, 15, 20, 26, 18, 20, 24, 30, 18, 20, 24, 26, 30, 22, 24, 28, 30, 28, 28, 28, 28, 30, 30, 26, 28, 30,
        30, 30, 30, 30, 30, 30, 30, 30, 30, 30, 30, 30, 30,
    ],
    [
        0, 10, 16, 26, 18, 24, 16, 18, 22, 22, 26, 30, 22, 22, 24, 24, 28, 28, 26, 26, 26, 26, 28, 28, 28, 28, 28, 28,
        28, 28, 28, 28, 28, 28, 28, 28, 28, 28, 28, 28, 28,
    ],
    [
        0, 13, 22, 18, 26, 18, 24, 18, 22, 20, 24, 28, 26, 24, 20, 30, 24, 28, 28, 26, 30, 28, 30, 30, 30, 30, 28, 30,
        30, 30, 30, 30, 30, 30, 30, 30, 30, 30, 30, 30, 30,
    ],
    [
        0, 17, 28, 22, 16, 22, 28, 26, 26, 24, 28, 24, 28, 22, 24, 24, 30, 28, 28, 26, 28, 30, 24, 30, 30, 30, 30, 30,
        30, 30, 30, 30, 30, 30, 30, 30, 30, 30, 30, 30, 30,
    ],
];

/// The number of error correction blocks, by level and version.
const BLOCKS: [[u8; 41]; 4] = [
    [
        0, 1, 1, 1, 1, 1, 2, 2, 2, 2, 4, 4, 4, 4, 4, 6, 6, 6, 6, 7, 8, 8, 9, 9, 10, 12, 12, 12, 13, 14, 15, 16, 17, 18,
        19, 19, 20, 21, 22, 24, 25,
    ],
    [
        0, 1, 1, 1, 2, 2, 4, 4, 4, 5, 5, 5, 8, 9, 9, 10, 10, 11, 13, 14, 16, 17, 17, 18, 20, 21, 23, 25, 26, 28, 29,
        31, 33, 35, 37, 38, 40, 43, 45, 47, 49,
    ],
    [
        0, 1, 1, 2, 2, 4, 4, 6, 6, 8, 8, 8, 10, 12, 16, 12, 17, 16, 18, 21, 20, 23, 23, 25, 27, 29, 34, 34, 35, 38, 40,
        43, 45, 48, 51, 53, 56, 59, 62, 65, 68,
    ],
    [
        0, 1, 1, 2, 4, 4, 4, 5, 6, 8, 8, 11, 11, 16, 16, 18, 16, 19, 21, 25, 25, 25, 34, 30, 32, 35, 37, 40, 42, 45,
        48, 51, 54, 57, 60, 63, 66, 70, 74, 77, 81,
    ],
];

/// The table's row of a level.
fn row(ecl: QrErrorCorrection) -> usize {
    match ecl {
        QrErrorCorrection::L => 0,
        QrErrorCorrection::M => 1,
        QrErrorCorrection::Q => 2,
        QrErrorCorrection::H => 3,
    }
}

/// A version's side, modules.
pub(crate) fn size_of(version: u8) -> usize {
    version as usize * 4 + 17
}

/// The modules of a version that carry codewords (and the remainder bits): all but the function patterns and the
/// format and version information.
pub(crate) fn raw_data_modules(version: u8) -> usize {
    let v = version as usize;
    let mut n = (16 * v + 128) * v + 64;
    if v >= 2 {
        let align = v / 7 + 2;
        n -= (25 * align - 10) * align - 55;
        if v >= 7 {
            n -= 36;
        }
    }
    n
}

/// The codewords of a version (data and error correction).
pub(crate) fn total_codewords(version: u8) -> usize {
    raw_data_modules(version) / 8
}

/// The error correction codewords of each block and the number of blocks.
pub(crate) fn blocks(version: u8, ecl: QrErrorCorrection) -> (usize, usize) {
    let r = row(ecl);
    (ECC_PER_BLOCK[r][version as usize] as usize, BLOCKS[r][version as usize] as usize)
}

/// The data codewords of a version at a level.
pub(crate) fn data_codewords(version: u8, ecl: QrErrorCorrection) -> usize {
    let (ecc, n) = blocks(version, ecl);
    total_codewords(version) - ecc * n
}

/// The lengths of each block's data, in order: the short blocks first, those one codeword longer after.
pub(crate) fn block_lengths(version: u8, ecl: QrErrorCorrection) -> Vec<usize> {
    let (_, n) = blocks(version, ecl);
    let data = data_codewords(version, ecl);
    let short = data / n;
    let long = data % n;
    (0..n).map(|i| if i < n - long { short } else { short + 1 }).collect()
}

/// The centers of the alignment patterns along an axis (each pair of them a pattern, but those over a finder).
pub(crate) fn alignment_positions(version: u8) -> Vec<usize> {
    if version == 1 {
        return Vec::new();
    }
    let v = version as usize;
    let count = v / 7 + 2;
    let step = if v == 32 { 26 } else { (v * 4 + count * 2 + 1) / (count * 2 - 2) * 2 };
    let mut out = vec![0usize; count];
    out[0] = 6;
    let mut pos = size_of(version) - 7;
    for i in (1..count).rev() {
        out[i] = pos;
        pos = pos.saturating_sub(step);
    }
    out
}

/// A level's two bits in the format information.
pub(crate) fn format_bits_of(ecl: QrErrorCorrection) -> u32 {
    match ecl {
        QrErrorCorrection::L => 1,
        QrErrorCorrection::M => 0,
        QrErrorCorrection::Q => 3,
        QrErrorCorrection::H => 2,
    }
}

/// The 15 bits of the format information of a level and mask: BCH(15, 5) coded, masked with 0x5412.
pub(crate) fn format_info(ecl: QrErrorCorrection, mask: u8) -> u32 {
    let data = (format_bits_of(ecl) << 3) | mask as u32;
    let mut rem = data;
    for _ in 0..10 {
        rem = (rem << 1) ^ ((rem >> 9) * 0x537);
    }
    ((data << 10) | (rem & 0x3FF)) ^ 0x5412
}

/// The 18 bits of a version's information (versions 7 and up): BCH(18, 6) coded.
pub(crate) fn version_info(version: u8) -> u32 {
    let data = version as u32;
    let mut rem = data;
    for _ in 0..12 {
        rem = (rem << 1) ^ ((rem >> 11) * 0x1F25);
    }
    (data << 12) | (rem & 0xFFF)
}

/// The number of bits a segment's character count takes in a version, for a mode's (numeric, alphanumeric, byte,
/// kanji) lengths in versions 1–9, 10–26 and 27–40.
pub(crate) fn count_bits(lengths: [u8; 3], version: u8) -> usize {
    lengths[match version {
        1..=9 => 0,
        10..=26 => 1,
        _ => 2,
    }] as usize
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_tables_add_up() {
        for v in 1..=40u8 {
            for ecl in [QrErrorCorrection::L, QrErrorCorrection::M, QrErrorCorrection::Q, QrErrorCorrection::H] {
                let lengths = block_lengths(v, ecl);
                assert_eq!(lengths.iter().sum::<usize>(), data_codewords(v, ecl));
                let (ecc, _) = blocks(v, ecl);
                // (a block is at most 255 codewords)
                assert!(lengths.iter().all(|l| l + ecc <= 255));
            }
        }
        assert_eq!(total_codewords(1), 26);
        assert_eq!(total_codewords(40), 3706);
        assert_eq!(data_codewords(1, QrErrorCorrection::M), 16);
        assert_eq!(data_codewords(40, QrErrorCorrection::L), 2956);
        assert_eq!(alignment_positions(2), vec![6, 18]);
        assert_eq!(alignment_positions(7), vec![6, 22, 38]);
        assert_eq!(alignment_positions(32), vec![6, 34, 60, 86, 112, 138]);
        assert_eq!(alignment_positions(40), vec![6, 30, 58, 86, 114, 142, 170]);
    }

    /// ISO/IEC 18004's annex C: the format information of each level with mask 0, and version 7's information.
    #[test]
    fn format_and_version_information_are_the_standards() {
        assert_eq!(format_info(QrErrorCorrection::L, 0), 0b111011111000100);
        assert_eq!(format_info(QrErrorCorrection::M, 0), 0b101010000010010);
        assert_eq!(format_info(QrErrorCorrection::Q, 0), 0b011010101011111);
        assert_eq!(format_info(QrErrorCorrection::H, 0), 0b001011010001001);
        assert_eq!(format_info(QrErrorCorrection::M, 2), 0b101111001111100);
        assert_eq!(version_info(7), 0b000111110010010100);
        assert_eq!(version_info(40), 0b101000110001101001);
    }
}
