//! What the fuzz targets share: inputs cut into packets, and the limits that keep one run short (a fuzzer's input
//! is small, but a decoder asked for a huge picture or a long stream would spend seconds on it).

/// The most packets, frames or units one input gives a decoder.
pub const MAX_PACKETS: usize = 64;

/// `data` as packets of a decoder that takes them one by one (Opus, a Vorbis or Theora stream without its Ogg): each
/// a little-endian `u16` length, then that many bytes (the last as many as are left).
pub fn length_prefixed(mut data: &[u8]) -> Vec<&[u8]> {
    let mut packets = Vec::new();
    while data.len() >= 2 && packets.len() < MAX_PACKETS {
        let n = u16::from_le_bytes([data[0], data[1]]) as usize;
        let n = n.min(data.len() - 2);
        packets.push(&data[2..2 + n]);
        data = &data[2 + n..];
    }
    packets
}

/// The text of `data`, if it is UTF-8 (the parsers of text take `&str`).
pub fn text(data: &[u8]) -> Option<&str> {
    std::str::from_utf8(data).ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn packets_are_length_prefixed_the_last_cut_short() {
        assert_eq!(length_prefixed(&[2, 0, 7, 8, 5, 0, 9]), vec![&[7u8, 8][..], &[9u8][..]]);
        assert!(length_prefixed(&[1]).is_empty());
    }
}
