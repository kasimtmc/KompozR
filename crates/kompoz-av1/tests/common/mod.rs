//! The tests' shared parts: AV1 containers (IVF; OBU streams, low-overhead and Annex B) read into temporal units,
//! a decode loop, and the MD5 of the decoded frames as dav1d's `--verify` computes it.

#![allow(dead_code)]

use kompoz_av1::{Av1Decoder, Av1DecoderSettings, Frame};

/// The data units a file gives the decoder, one `send_data` each.
pub fn read_units(file: &[u8]) -> Vec<Vec<u8>> {
    if file.starts_with(b"DKIF") {
        read_ivf(file)
    } else if annexb_probe(file) {
        read_annexb(file)
    } else {
        read_section5(file)
    }
}

/// IVF: a 32-byte header (its length at bytes 6..8), then frames of a 12-byte header (size, timestamp) each.
pub fn read_ivf(file: &[u8]) -> Vec<Vec<u8>> {
    let header_len = u16::from_le_bytes([file[6], file[7]]) as usize;
    let mut pos = header_len;
    let mut units = Vec::new();
    while pos + 12 <= file.len() {
        let size = u32::from_le_bytes(file[pos..pos + 4].try_into().unwrap()) as usize;
        pos += 12;
        if pos + size > file.len() {
            break;
        }
        units.push(file[pos..pos + size].to_vec());
        pos += size;
    }
    units
}

fn leb128(data: &[u8], pos: &mut usize) -> Option<usize> {
    let mut value = 0usize;
    for i in 0..8 {
        let byte = *data.get(*pos)?;
        *pos += 1;
        value |= ((byte & 0x7f) as usize) << (i * 7);
        if byte & 0x80 == 0 {
            return Some(value);
        }
    }
    None
}

/// An OBU's type and the length of its header (with its size field, if any) and payload at `pos`.
fn obu_at(data: &[u8], pos: usize, has_size_expected: bool) -> Option<(u8, usize)> {
    let header = *data.get(pos)?;
    let obu_type = (header >> 3) & 0xf;
    let has_extension = header & 4 != 0;
    let has_size = header & 2 != 0;
    let mut p = pos + 1 + has_extension as usize;
    if has_size {
        let size = leb128(data, &mut p)?;
        Some((obu_type, p + size - pos))
    } else if has_size_expected {
        None
    } else {
        Some((obu_type, data.len() - pos))
    }
}

/// A low-overhead (Section 5) OBU stream: split into temporal units at temporal delimiters.
pub fn read_section5(file: &[u8]) -> Vec<Vec<u8>> {
    let mut units: Vec<Vec<u8>> = Vec::new();
    let mut pos = 0;
    while pos < file.len() {
        let Some((obu_type, len)) = obu_at(file, pos, true) else { break };
        if pos + len > file.len() {
            break;
        }
        if obu_type == 2 || units.is_empty() {
            units.push(Vec::new());
        }
        units.last_mut().unwrap().extend_from_slice(&file[pos..pos + len]);
        pos += len;
    }
    units
}

fn annexb_probe(file: &[u8]) -> bool {
    let mut pos = 0;
    let Some(tu) = leb128(file, &mut pos) else { return false };
    let start = pos;
    let Some(fu) = leb128(file, &mut pos) else { return false };
    if fu + (pos - start) > tu {
        return false;
    }
    let Some(obu_len) = leb128(file, &mut pos) else { return false };
    if obu_len == 0 || obu_len >= fu {
        return false;
    }
    // The first OBU: a temporal delimiter.
    matches!(file.get(pos), Some(h) if (h >> 3) & 0xf == 2)
}

/// Annex B: temporal units of frame units of length-prefixed OBUs; each OBU is given on its own.
pub fn read_annexb(file: &[u8]) -> Vec<Vec<u8>> {
    let mut units = Vec::new();
    let mut pos = 0;
    while pos < file.len() {
        let Some(tu) = leb128(file, &mut pos) else { break };
        let tu_end = (pos + tu).min(file.len());
        while pos < tu_end {
            let Some(fu) = leb128(file, &mut pos) else { return units };
            let fu_end = (pos + fu).min(tu_end);
            while pos < fu_end {
                let Some(obu) = leb128(file, &mut pos) else { return units };
                let end = (pos + obu).min(fu_end);
                units.push(file[pos..end].to_vec());
                pos = end;
            }
        }
    }
    units
}

/// Decodes every unit with `settings`, calling `each` with every frame in output order.
pub fn decode(units: &[Vec<u8>], settings: Av1DecoderSettings, mut each: impl FnMut(&Frame)) -> Result<usize, String> {
    let mut decoder = Av1Decoder::new(settings).map_err(|e| e.to_string())?;
    let mut frames = 0;
    for (i, unit) in units.iter().enumerate() {
        decoder.send_data(unit, i as i64).map_err(|e| format!("unit {i}: {e}"))?;
        while let Some(frame) = decoder.get_picture().map_err(|e| format!("unit {i}: {e}"))? {
            each(&frame);
            frames += 1;
        }
    }
    decoder.drain();
    while let Some(frame) = decoder.get_picture().map_err(|e| format!("drain: {e}"))? {
        each(&frame);
        frames += 1;
    }
    Ok(frames)
}

/// Each plane's rows, as dav1d's MD5 muxer hashes them (samples little-endian).
pub fn for_each_row(frame: &Frame, mut row: impl FnMut(&[u8])) {
    for p in 0..frame.plane_count() {
        for y in 0..frame.planes[p].height {
            let r = frame.row(p, y);
            if cfg!(target_endian = "big") && frame.is_high_bit_depth() {
                let swapped: Vec<u8> = r.chunks(2).flat_map(|s| [s[1], s[0]]).collect();
                row(&swapped);
            } else {
                row(r);
            }
        }
    }
}

/// MD5 (RFC 1321), streaming.
pub struct Md5 {
    state: [u32; 4],
    buffer: Vec<u8>,
    len: u64,
}

impl Default for Md5 {
    fn default() -> Self {
        Self { state: [0x67452301, 0xefcdab89, 0x98badcfe, 0x10325476], buffer: Vec::with_capacity(64), len: 0 }
    }
}

impl Md5 {
    const S: [u32; 64] = [
        7, 12, 17, 22, 7, 12, 17, 22, 7, 12, 17, 22, 7, 12, 17, 22, 5, 9, 14, 20, 5, 9, 14, 20, 5, 9, 14, 20, 5, 9, 14,
        20, 4, 11, 16, 23, 4, 11, 16, 23, 4, 11, 16, 23, 4, 11, 16, 23, 6, 10, 15, 21, 6, 10, 15, 21, 6, 10, 15, 21, 6,
        10, 15, 21,
    ];

    fn k(i: usize) -> u32 {
        ((i as f64 + 1.0).sin().abs() * 4294967296.0) as u32
    }

    fn block(&mut self, block: &[u8]) {
        let m: Vec<u32> = block.chunks(4).map(|c| u32::from_le_bytes(c.try_into().unwrap())).collect();
        let [mut a, mut b, mut c, mut d] = self.state;
        for i in 0..64 {
            let (f, g) = match i / 16 {
                0 => ((b & c) | (!b & d), i),
                1 => ((d & b) | (!d & c), (5 * i + 1) % 16),
                2 => (b ^ c ^ d, (3 * i + 5) % 16),
                _ => (c ^ (b | !d), (7 * i) % 16),
            };
            let f = f.wrapping_add(a).wrapping_add(Self::k(i)).wrapping_add(m[g]);
            a = d;
            d = c;
            c = b;
            b = b.wrapping_add(f.rotate_left(Self::S[i]));
        }
        for (s, v) in self.state.iter_mut().zip([a, b, c, d]) {
            *s = s.wrapping_add(v);
        }
    }

    pub fn update(&mut self, mut data: &[u8]) {
        self.len += data.len() as u64;
        if !self.buffer.is_empty() {
            let take = (64 - self.buffer.len()).min(data.len());
            self.buffer.extend_from_slice(&data[..take]);
            data = &data[take..];
            if self.buffer.len() == 64 {
                let block = std::mem::take(&mut self.buffer);
                self.block(&block);
                self.buffer = block;
                self.buffer.clear();
            }
        }
        while data.len() >= 64 {
            self.block(&data[..64]);
            data = &data[64..];
        }
        self.buffer.extend_from_slice(data);
    }

    pub fn hex(mut self) -> String {
        let bits = self.len.wrapping_mul(8);
        let mut pad = vec![0x80u8];
        while (self.buffer.len() + pad.len()) % 64 != 56 {
            pad.push(0);
        }
        pad.extend_from_slice(&bits.to_le_bytes());
        let len = self.len;
        self.update(&pad);
        self.len = len;
        self.state.iter().flat_map(|s| s.to_le_bytes()).map(|b| format!("{b:02x}")).collect()
    }
}

/// The MD5 of the frames of `units` decoded with `settings` (dav1d's `--verify`): every frame, or the first `limit`
/// (dav1d's `--limit`) if not 0; and how many frames were hashed.
pub fn md5_of(units: &[Vec<u8>], settings: Av1DecoderSettings, limit: usize) -> Result<(String, usize), String> {
    let mut md5 = Md5::default();
    let mut hashed = 0;
    decode(units, settings, |f| {
        if limit == 0 || hashed < limit {
            for_each_row(f, |r| md5.update(r));
            hashed += 1;
        }
    })?;
    Ok((md5.hex(), hashed))
}
