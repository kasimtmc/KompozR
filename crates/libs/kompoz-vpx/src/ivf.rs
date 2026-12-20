//! IVF, the simple container libvpx's tools write VP8 and VP9 streams in: a 32-byte file header, then frames each
//! with a 12-byte header (size, timestamp). For tests, tools and raw elementary streams; players read WebM/MP4.

use crate::Error;

/// A parsed IVF file's header.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct IvfHeader {
    /// The codec's FourCC (`VP80`, `VP90`).
    pub fourcc: [u8; 4],
    pub width: u16,
    pub height: u16,
    /// The time base's denominator and numerator (a timestamp `t` is `t * numerator / denominator` seconds).
    pub rate: u32,
    pub scale: u32,
    pub frame_count: u32,
}

/// One frame of an IVF file.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct IvfFrame<'a> {
    pub timestamp: u64,
    pub data: &'a [u8],
}

/// Reads an IVF file held in memory.
pub struct IvfReader<'a> {
    pub header: IvfHeader,
    rest: &'a [u8],
}

impl<'a> IvfReader<'a> {
    pub fn new(data: &'a [u8]) -> Result<IvfReader<'a>, Error> {
        if data.len() < 32 || &data[0..4] != b"DKIF" {
            return Err(Error::Invalid("not an IVF file"));
        }
        let u16_at = |i: usize| u16::from_le_bytes([data[i], data[i + 1]]);
        let u32_at = |i: usize| u32::from_le_bytes(data[i..i + 4].try_into().unwrap());
        let header_len = u16_at(6) as usize;
        if header_len < 32 || header_len > data.len() {
            return Err(Error::Invalid("bad IVF header size"));
        }
        let header = IvfHeader {
            fourcc: data[8..12].try_into().unwrap(),
            width: u16_at(12),
            height: u16_at(14),
            rate: u32_at(16),
            scale: u32_at(20),
            frame_count: u32_at(24),
        };
        Ok(IvfReader { header, rest: &data[header_len..] })
    }
}

impl<'a> Iterator for IvfReader<'a> {
    type Item = Result<IvfFrame<'a>, Error>;

    fn next(&mut self) -> Option<Self::Item> {
        if self.rest.is_empty() {
            return None;
        }
        if self.rest.len() < 12 {
            self.rest = &[];
            return Some(Err(Error::Truncated));
        }
        let size = u32::from_le_bytes(self.rest[0..4].try_into().unwrap()) as usize;
        let timestamp = u64::from_le_bytes(self.rest[4..12].try_into().unwrap());
        if self.rest.len() < 12 + size {
            self.rest = &[];
            return Some(Err(Error::Truncated));
        }
        let data = &self.rest[12..12 + size];
        self.rest = &self.rest[12 + size..];
        Some(Ok(IvfFrame { timestamp, data }))
    }
}
