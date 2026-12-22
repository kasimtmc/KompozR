//! FLAC's two checksums: the frame header's CRC-8 (polynomial x^8 + x^2 + x + 1) and the frame's CRC-16
//! (x^16 + x^15 + x^2 + 1), both MSB first, starting from 0, without a final XOR.

/// Whether a wrong checksum is an error: always, but under cargo-fuzz (`cfg(fuzzing)`, the repository's fuzz/), where
/// it is let through, so the fuzzer's changes reach the subframes the checksums guard.
#[allow(unexpected_cfgs)]
pub(crate) const CHECKED: bool = !cfg!(fuzzing);

const fn crc8_table() -> [u8; 256] {
    let mut t = [0u8; 256];
    let mut i = 0;
    while i < 256 {
        let mut c = i as u8;
        let mut b = 0;
        while b < 8 {
            c = if c & 0x80 != 0 { (c << 1) ^ 0x07 } else { c << 1 };
            b += 1;
        }
        t[i] = c;
        i += 1;
    }
    t
}

/// The CRC-16 tables for 8 bytes at a time: `T[0]` is the byte-wise table, `T[k][i]` is the CRC of byte `i`
/// followed by `k` zero bytes.
const fn crc16_tables() -> [[u16; 256]; 8] {
    let mut t = [[0u16; 256]; 8];
    let mut i = 0;
    while i < 256 {
        let mut c = (i as u16) << 8;
        let mut b = 0;
        while b < 8 {
            c = if c & 0x8000 != 0 { (c << 1) ^ 0x8005 } else { c << 1 };
            b += 1;
        }
        t[0][i] = c;
        i += 1;
    }
    let mut k = 1;
    while k < 8 {
        let mut i = 0;
        while i < 256 {
            let prev = t[k - 1][i];
            t[k][i] = (prev << 8) ^ t[0][(prev >> 8) as usize];
            i += 1;
        }
        k += 1;
    }
    t
}

static CRC8: [u8; 256] = crc8_table();
static CRC16: [[u16; 256]; 8] = crc16_tables();

/// The CRC-8 of `data`.
pub(crate) fn crc8(data: &[u8]) -> u8 {
    data.iter().fold(0, |c, &b| CRC8[(c ^ b) as usize])
}

/// The CRC-16 of `data`.
pub(crate) fn crc16(data: &[u8]) -> u16 {
    let mut c = 0u16;
    let (chunks, rest) = data.as_chunks::<8>();
    for ch in chunks {
        let [h, l] = c.to_be_bytes();
        c = CRC16[7][(ch[0] ^ h) as usize]
            ^ CRC16[6][(ch[1] ^ l) as usize]
            ^ CRC16[5][ch[2] as usize]
            ^ CRC16[4][ch[3] as usize]
            ^ CRC16[3][ch[4] as usize]
            ^ CRC16[2][ch[5] as usize]
            ^ CRC16[1][ch[6] as usize]
            ^ CRC16[0][ch[7] as usize];
    }
    for &b in rest {
        c = (c << 8) ^ CRC16[0][((c >> 8) as u8 ^ b) as usize];
    }
    c
}

#[cfg(test)]
mod tests {
    use super::*;

    fn crc16_bitwise(data: &[u8]) -> u16 {
        let mut c = 0u16;
        for &b in data {
            c ^= (b as u16) << 8;
            for _ in 0..8 {
                c = if c & 0x8000 != 0 { (c << 1) ^ 0x8005 } else { c << 1 };
            }
        }
        c
    }

    #[test]
    fn slice_by_8_matches_bitwise() {
        let data: Vec<u8> = (0..1000u32).map(|i| (i.wrapping_mul(2654435761) >> 13) as u8).collect();
        for n in [0, 1, 7, 8, 9, 15, 16, 17, 999, 1000] {
            assert_eq!(crc16(&data[..n]), crc16_bitwise(&data[..n]), "{n}");
        }
        // The check value of CRC-16/UMTS (this polynomial, MSB first, no XORs).
        assert_eq!(crc16(b"123456789"), 0xFEE8);
        // The check value of CRC-8/SMBUS.
        assert_eq!(crc8(b"123456789"), 0xF4);
    }
}
