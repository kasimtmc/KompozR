//! The frames' CRC-16 (ISO/IEC 11172-3 2.4.3.1): generator x^16 + x^15 + x^2 + 1, initial value all ones, over the
//! header's last 16 bits and then the protected bits after the CRC word (Layer I: the bit allocation; Layer II:
//! the bit allocation and the scalefactor selection; Layer III: the side information).

/// Whether the CRC word after the header matches the header and the first `protected_bits` bits after the word;
/// false if the frame is too short to hold them.
pub(crate) fn check(frame: &[u8], protected_bits: usize) -> bool {
    let Some(stored) = frame.get(4..6) else { return false };
    let stored = u16::from_be_bytes([stored[0], stored[1]]);
    let bytes = protected_bits.div_ceil(8);
    let Some(body) = frame.get(6..6 + bytes) else { return false };
    let mut crc = 0xffffu16;
    let mut feed = |byte: u8, bits: usize| {
        for i in 0..bits {
            let bit = (byte >> (7 - i)) & 1;
            let top = (crc >> 15) as u8 & 1;
            crc <<= 1;
            if top ^ bit != 0 {
                crc ^= 0x8005;
            }
        }
    };
    feed(frame[2], 8);
    feed(frame[3], 8);
    for (i, &b) in body.iter().enumerate() {
        feed(b, (protected_bits - i * 8).min(8));
    }
    crc == stored
}
