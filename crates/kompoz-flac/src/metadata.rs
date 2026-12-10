//! FLAC's metadata blocks (RFC 9639 section 8): STREAMINFO, SEEKTABLE and VORBIS_COMMENT read, the others skipped;
//! as a native file, an MP4 `dfLa` box and Ogg FLAC's first packet carry them.

use crate::Error;

/// The stream's properties (the STREAMINFO block, RFC 9639 section 8.2).
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct StreamInfo {
    /// The smallest block size (samples per channel in a frame) of the stream, the last frame aside.
    pub min_block: u16,
    /// The largest block size; equal to `min_block` in a stream of fixed block size.
    pub max_block: u16,
    /// The smallest frame in bytes (0: not known).
    pub min_frame: u32,
    /// The largest frame in bytes (0: not known).
    pub max_frame: u32,
    /// Samples per second (0 only for a stream without audio).
    pub sample_rate: u32,
    /// 1 to 8.
    pub channels: u8,
    /// 4 to 32.
    pub bits_per_sample: u8,
    /// Samples per channel in the stream (0: not known).
    pub total_samples: u64,
    /// The MD5 of the decoded samples (see [`Md5`](crate::Md5)); all zeros when the encoder did not compute it.
    pub md5: [u8; 16],
}

impl StreamInfo {
    /// The length of STREAMINFO's body.
    pub const LEN: usize = 34;

    /// Reads a STREAMINFO block's 34-byte body (without the block header).
    pub fn parse(block: &[u8]) -> Result<StreamInfo, Error> {
        let b = block.get(..Self::LEN).ok_or(Error::Truncated)?;
        let be = |r: std::ops::Range<usize>| b[r].iter().fold(0u64, |v, &x| v << 8 | x as u64);
        let packed = be(10..18);
        let info = StreamInfo {
            min_block: be(0..2) as u16,
            max_block: be(2..4) as u16,
            min_frame: be(4..7) as u32,
            max_frame: be(7..10) as u32,
            sample_rate: (packed >> 44) as u32,
            channels: ((packed >> 41) & 7) as u8 + 1,
            bits_per_sample: ((packed >> 36) & 31) as u8 + 1,
            total_samples: packed & ((1 << 36) - 1),
            md5: b[18..34].try_into().unwrap_or_default(),
        };
        if info.bits_per_sample < 4 {
            return Err(Error::Invalid("fewer than 4 bits per sample"));
        }
        if info.min_block > info.max_block {
            return Err(Error::Invalid("STREAMINFO's smallest block is larger than its largest"));
        }
        Ok(info)
    }
}

/// A point of the SEEKTABLE block (RFC 9639 section 8.5).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct SeekPoint {
    /// The first sample (per channel) of the frame the point names.
    pub sample: u64,
    /// That frame's offset in bytes from the first frame's start.
    pub offset: u64,
    /// The samples per channel in that frame.
    pub samples: u16,
}

/// The metadata blocks of a FLAC stream that a player uses; padding, application data, cue sheets and pictures are
/// skipped.
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct Metadata {
    /// The STREAMINFO block (always the first).
    pub stream_info: StreamInfo,
    /// The SEEKTABLE's points, placeholders left out (empty without a seek table).
    pub seek_table: Vec<SeekPoint>,
    /// The VORBIS_COMMENT block's fields, as (name, value) pairs in their order (names as written; Vorbis comment
    /// names are compared without regard to ASCII case). Text that isn't UTF-8 is read lossily.
    pub comments: Vec<(String, String)>,
    /// The VORBIS_COMMENT block's vendor string (empty without the block).
    pub vendor: String,
}

/// The block types this decoder reads.
const STREAMINFO: u8 = 0;
const SEEKTABLE: u8 = 3;
const VORBIS_COMMENT: u8 = 4;

impl Metadata {
    /// Reads a native FLAC stream's start: `"fLaC"` and the metadata blocks after it (as Matroska's CodecPrivate
    /// holds them too). Returns the metadata and the number of bytes the blocks take, where the first frame starts.
    pub fn parse_native(bytes: &[u8]) -> Result<(Metadata, usize), Error> {
        if bytes.len() < 4 {
            return Err(Error::Truncated);
        }
        if &bytes[..4] != b"fLaC" {
            return Err(Error::Invalid("not a FLAC stream (no \"fLaC\")"));
        }
        let (meta, used) = Self::parse_blocks(&bytes[4..], true)?;
        Ok((meta, used + 4))
    }

    /// Reads an MP4 `dfLa` box's payload (the FLACSpecificBox: version and flags in 4 bytes, then the metadata
    /// blocks, STREAMINFO first).
    pub fn parse_dfla(payload: &[u8]) -> Result<Metadata, Error> {
        let rest = payload.get(4..).ok_or(Error::Truncated)?;
        if payload[0] != 0 {
            return Err(Error::Unsupported("dfLa box version"));
        }
        Self::parse_blocks(rest, false).map(|(m, _)| m)
    }

    /// Reads Ogg FLAC's first packet: `"\x7FFLAC"`, the mapping's version (1.x), the number of header packets
    /// that follow, `"fLaC"` and the STREAMINFO block. The other metadata blocks come in the header packets that
    /// follow it, one block each: give them to [`add_block`](Self::add_block).
    pub fn parse_ogg_first(packet: &[u8]) -> Result<Metadata, Error> {
        if packet.len() < 13 {
            return Err(Error::Truncated);
        }
        if &packet[..5] != b"\x7FFLAC" || &packet[9..13] != b"fLaC" {
            return Err(Error::Invalid("not Ogg FLAC's first packet"));
        }
        if packet[5] != 1 {
            return Err(Error::Unsupported("Ogg FLAC mapping version"));
        }
        let (meta, _) = Self::parse_blocks(&packet[13..], false)?;
        Ok(meta)
    }

    /// Reads one more metadata block (its 4-byte header and body), such as an Ogg FLAC header packet after the
    /// first. Returns whether the block says it is the last.
    pub fn add_block(&mut self, block: &[u8]) -> Result<bool, Error> {
        let (last, _) = self.read_block(block)?;
        Ok(last)
    }

    /// Reads one block at the start of `bytes`: whether it's the last, and its length with its header.
    fn read_block(&mut self, bytes: &[u8]) -> Result<(bool, usize), Error> {
        let h = bytes.get(..4).ok_or(Error::Truncated)?;
        let last = h[0] & 0x80 != 0;
        let kind = h[0] & 0x7F;
        let len = (h[1] as usize) << 16 | (h[2] as usize) << 8 | h[3] as usize;
        let body = bytes.get(4..4 + len).ok_or(Error::Truncated)?;
        match kind {
            STREAMINFO => self.stream_info = StreamInfo::parse(body)?,
            SEEKTABLE => {
                if !len.is_multiple_of(18) {
                    return Err(Error::Invalid("seek table length"));
                }
                self.seek_table.clear();
                for p in body.as_chunks::<18>().0 {
                    let be = |r: std::ops::Range<usize>| p[r].iter().fold(0u64, |v, &x| v << 8 | x as u64);
                    let sample = be(0..8);
                    if sample != u64::MAX {
                        self.seek_table.push(SeekPoint { sample, offset: be(8..16), samples: be(16..18) as u16 });
                    }
                }
            }
            VORBIS_COMMENT => self.read_comments(body)?,
            127 => return Err(Error::Invalid("metadata block type 127")),
            _ => {}
        }
        Ok((last, 4 + len))
    }

    fn read_comments(&mut self, body: &[u8]) -> Result<(), Error> {
        fn take<'b>(rest: &mut &'b [u8], n: usize) -> Result<&'b [u8], Error> {
            if rest.len() < n {
                return Err(Error::Truncated);
            }
            let (a, b) = rest.split_at(n);
            *rest = b;
            Ok(a)
        }
        fn le32(rest: &mut &[u8]) -> Result<usize, Error> {
            let b = take(rest, 4)?;
            Ok(u32::from_le_bytes([b[0], b[1], b[2], b[3]]) as usize)
        }
        let mut rest = body;
        let n = le32(&mut rest)?;
        self.vendor = String::from_utf8_lossy(take(&mut rest, n)?).into_owned();
        let count = le32(&mut rest)?;
        self.comments.clear();
        for _ in 0..count {
            let n = le32(&mut rest)?;
            let field = String::from_utf8_lossy(take(&mut rest, n)?).into_owned();
            match field.split_once('=') {
                Some((name, value)) => self.comments.push((name.to_owned(), value.to_owned())),
                None => self.comments.push((field, String::new())),
            }
        }
        Ok(())
    }

    /// Reads blocks from the start of `bytes`, STREAMINFO first, until one says it's the last (or, when
    /// `need_last` is false, the bytes end).
    fn parse_blocks(bytes: &[u8], need_last: bool) -> Result<(Metadata, usize), Error> {
        let mut meta = Metadata::default();
        match bytes.first() {
            None => return Err(Error::Truncated),
            Some(b) if b & 0x7F != STREAMINFO => {
                return Err(Error::Invalid("the first metadata block isn't STREAMINFO"));
            }
            _ => {}
        }
        let mut pos = 0;
        loop {
            if !need_last && pos == bytes.len() {
                return Ok((meta, pos));
            }
            let (last, len) = meta.read_block(&bytes[pos..])?;
            pos += len;
            if last {
                return Ok((meta, pos));
            }
        }
    }
}
