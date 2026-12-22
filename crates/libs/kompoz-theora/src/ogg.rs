//! A minimal Ogg reader (RFC 3533): pages checked (capture pattern, version, CRC), their segments joined into
//! packets per logical stream. Bytes are pushed as they arrive (a file read whole or a network stream in pieces);
//! packets come out in the order they complete. Enough to find and feed a Theora stream; KompozR's media engine
//! has no Ogg demuxer of its own.

use std::collections::{HashMap, VecDeque};

/// Whether a page's wrong CRC makes it damaged: always, but under cargo-fuzz (`cfg(fuzzing)`, the repository's fuzz/),
/// where it is let through, so the fuzzer's changes reach the packets the CRC guards.
#[allow(unexpected_cfgs)]
const CHECKED: bool = !cfg!(fuzzing);

/// A packet of one logical stream.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct OggPacket {
    /// The logical stream's serial number.
    pub serial: u32,
    pub data: Vec<u8>,
    /// The page's granule position when this packet is the last one completed on its page (-1 or not the last:
    /// `None`).
    pub granule_position: Option<i64>,
    /// Whether this is the stream's first packet (its page is the beginning of the stream).
    pub first: bool,
    /// Whether this packet ends the stream (its page is the end of the stream and it is the page's last packet).
    pub last: bool,
}

/// The Ogg reader: [`OggReader::push`] bytes, take [`OggReader::next_packet`]s.
#[derive(Default)]
pub struct OggReader {
    buffer: Vec<u8>,
    /// Where unread bytes start in `buffer`.
    start: usize,
    /// Each stream's packet continuing on the next page.
    partial: HashMap<u32, Vec<u8>>,
    /// Streams whose first page has been seen.
    started: HashMap<u32, bool>,
    packets: VecDeque<OggPacket>,
    /// Pages skipped because they were damaged (bad CRC, a broken header).
    pub damaged_pages: usize,
}

impl OggReader {
    pub fn new() -> OggReader {
        OggReader::default()
    }

    /// More of the stream.
    pub fn push(&mut self, bytes: &[u8]) {
        if self.start > 0 && self.start * 2 > self.buffer.len() {
            self.buffer.drain(..self.start);
            self.start = 0;
        }
        self.buffer.extend_from_slice(bytes);
        while self.read_page() {}
    }

    /// The next complete packet, if one is in.
    pub fn next_packet(&mut self) -> Option<OggPacket> {
        self.packets.pop_front()
    }

    /// Finds the first Theora stream among the packets read so far and takes its three header packets (the
    /// packets before them stay queued, other streams' and its own after the headers): `(serial, [identification,
    /// comment, setup])`. `None` until all three are in.
    pub fn theora_headers(&mut self) -> Option<(u32, [Vec<u8>; 3])> {
        let serial = self.packets.iter().find(|p| p.data.starts_with(b"\x80theora"))?.serial;
        let indices: Vec<usize> = self
            .packets
            .iter()
            .enumerate()
            .filter(|(_, p)| p.serial == serial && crate::is_header_packet(&p.data))
            .map(|(i, _)| i)
            .take(3)
            .collect();
        if indices.len() < 3 {
            return None;
        }
        let mut headers: Vec<Vec<u8>> = Vec::new();
        for &i in indices.iter().rev() {
            headers.push(self.packets.remove(i).unwrap().data);
        }
        headers.reverse();
        let [a, b, c]: [Vec<u8>; 3] = headers.try_into().unwrap();
        Some((serial, [a, b, c]))
    }

    /// Reads one page if a whole one is buffered (skipping garbage before it); false when more bytes are needed.
    fn read_page(&mut self) -> bool {
        let data = &self.buffer[self.start..];
        let Some(at) = data.windows(4).position(|w| w == b"OggS") else {
            // Keep the last 3 bytes: a capture pattern may be split.
            self.start += data.len().saturating_sub(3);
            return false;
        };
        self.start += at;
        let data = &self.buffer[self.start..];
        if data.len() < 27 {
            return false;
        }
        let segments = data[26] as usize;
        if data.len() < 27 + segments {
            return false;
        }
        let lacing = &data[27..27 + segments];
        let body_length: usize = lacing.iter().map(|&l| l as usize).sum();
        let page_length = 27 + segments + body_length;
        if data.len() < page_length {
            return false;
        }
        let page = &data[..page_length];
        let mut checked = page.to_vec();
        checked[22..26].fill(0);
        let crc = u32::from_le_bytes(page[22..26].try_into().unwrap());
        if page[4] != 0 || (CHECKED && crc32(&checked) != crc) {
            // Not a page (or a damaged one): look for the next capture pattern.
            self.damaged_pages += 1;
            self.start += 1;
            return true;
        }
        let flags = page[5];
        let continued = flags & 1 != 0;
        let first_page = flags & 2 != 0;
        let last_page = flags & 4 != 0;
        let granule = i64::from_le_bytes(page[6..14].try_into().unwrap());
        let serial = u32::from_le_bytes(page[14..18].try_into().unwrap());
        let body = &page[27 + segments..];

        let open = self.partial.remove(&serial);
        // A continued packet whose start was lost (joined mid-stream, a damaged page) is dropped, and so is an open
        // packet the page doesn't continue.
        let mut dropping = continued && open.is_none();
        let mut packet = if continued { open.unwrap_or_default() } else { Vec::new() };
        let mut completed = Vec::new();
        let mut at = 0;
        for &length in lacing {
            if !dropping {
                packet.extend_from_slice(&body[at..at + length as usize]);
            }
            at += length as usize;
            if length < 255 {
                if dropping {
                    dropping = false;
                } else {
                    completed.push(std::mem::take(&mut packet));
                }
            }
        }
        if !dropping && lacing.last() == Some(&255) {
            self.partial.insert(serial, packet);
        }
        let count = completed.len();
        for (i, data) in completed.into_iter().enumerate() {
            let started = self.started.entry(serial).or_insert(false);
            let first = first_page && !*started;
            *started = true;
            let last_on_page = i + 1 == count;
            self.packets.push_back(OggPacket {
                serial,
                data,
                granule_position: (last_on_page && granule != -1).then_some(granule),
                first,
                last: last_page && last_on_page,
            });
        }
        self.start += page_length;
        true
    }
}

/// Ogg's CRC-32 (polynomial 0x04c11db7, not reflected, initial 0).
fn crc32(data: &[u8]) -> u32 {
    static TABLE: std::sync::OnceLock<[u32; 256]> = std::sync::OnceLock::new();
    let table = TABLE.get_or_init(|| {
        std::array::from_fn(|i| {
            let mut r = (i as u32) << 24;
            for _ in 0..8 {
                r = if r & 0x8000_0000 != 0 { r << 1 ^ 0x04c1_1db7 } else { r << 1 };
            }
            r
        })
    });
    data.iter().fold(0u32, |crc, &b| crc << 8 ^ table[((crc >> 24) as u8 ^ b) as usize])
}

#[cfg(test)]
mod tests {
    use super::*;

    fn page(serial: u32, sequence: u32, flags: u8, granule: i64, lacing: &[u8], body: &[u8]) -> Vec<u8> {
        let mut p = b"OggS".to_vec();
        p.push(0);
        p.push(flags);
        p.extend_from_slice(&granule.to_le_bytes());
        p.extend_from_slice(&serial.to_le_bytes());
        p.extend_from_slice(&sequence.to_le_bytes());
        p.extend_from_slice(&[0; 4]);
        p.push(lacing.len() as u8);
        p.extend_from_slice(lacing);
        p.extend_from_slice(body);
        let crc = crc32(&p);
        p[22..26].copy_from_slice(&crc.to_le_bytes());
        p
    }

    #[test]
    fn packets_span_pages_and_damage_is_skipped() {
        let long: Vec<u8> = (0..300).map(|i| i as u8).collect();
        let mut stream = page(7, 0, 2, 0, &[3], b"abc");
        stream.extend(b"garbage");
        stream.extend(page(7, 1, 0, -1, &[255], &long[..255]));
        let mut bad = page(9, 0, 0, 5, &[1], b"x");
        bad[28] ^= 1;
        stream.extend(bad);
        stream.extend(page(7, 2, 1 | 4, 42, &[45, 2], &[&long[255..], &b"hi"[..]].concat()));
        let mut reader = OggReader::new();
        // In small pieces, as a network gives them.
        for chunk in stream.chunks(7) {
            reader.push(chunk);
        }
        let packets: Vec<_> = std::iter::from_fn(|| reader.next_packet()).collect();
        assert_eq!(packets.len(), 3);
        assert_eq!(packets[0].data, b"abc");
        assert!(packets[0].first);
        assert_eq!(packets[1].data, long);
        assert_eq!(packets[1].granule_position, None);
        assert_eq!(packets[2].data, b"hi");
        assert_eq!(packets[2].granule_position, Some(42));
        assert!(packets[2].last);
        assert_eq!(reader.damaged_pages, 1);
    }
}
