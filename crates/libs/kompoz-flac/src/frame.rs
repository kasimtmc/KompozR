//! The frame header (RFC 9639 section 9.1).

use crate::crc::{CHECKED, crc8};
use crate::{Error, StreamInfo};

/// How a frame's channels are coded (RFC 9639 section 9.1.3).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum ChannelMode {
    /// 1 to 8 channels, each coded as it is.
    Independent,
    /// Left, then side (left - right).
    LeftSide,
    /// Side (left - right), then right.
    RightSide,
    /// Mid ((left + right) >> 1), then side.
    MidSide,
}

/// A frame's header: its sync code, fields and CRC-8 (RFC 9639 section 9.1).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct FrameHeader {
    /// Samples per channel in the frame.
    pub block_size: u32,
    /// Samples per second; `None` when the header refers to STREAMINFO's and none was given (or it says 0).
    pub sample_rate: Option<u32>,
    /// 1 to 8.
    pub channels: u8,
    /// Bits per sample; `None` when the header refers to STREAMINFO's and none was given (or it says 0).
    pub bits: Option<u8>,
    /// Whether the stream has a variable block size (then [`number`](Self::number) is a sample number).
    pub variable: bool,
    /// The frame's number (fixed block size) or its first sample's number (variable block size).
    pub number: u64,
    /// The header's length in bytes, its CRC-8 included: where the first subframe starts.
    pub header_len: usize,
}

impl FrameHeader {
    /// A frame header at the start of `bytes` (sync code, fields, CRC-8 checked), for demuxers scanning a native
    /// file; `None` if `bytes` doesn't start with a valid one (or ends inside it). `info` supplies the sample rate
    /// and bits per sample of a header that refers to STREAMINFO for them.
    pub fn parse(bytes: &[u8], info: Option<&StreamInfo>) -> Option<FrameHeader> {
        Self::read(bytes, info).ok().map(|(h, _)| h)
    }

    /// The first sample (per channel) this frame holds (fixed block size: [`number`](Self::number) times
    /// STREAMINFO's block size).
    pub fn first_sample(&self, info: &StreamInfo) -> u64 {
        if self.variable {
            self.number
        } else {
            let block = if info.max_block != 0 { info.max_block as u64 } else { self.block_size as u64 };
            self.number.wrapping_mul(block)
        }
    }

    /// Reads the header at the start of `bytes`, telling a truncated header from an invalid one.
    pub(crate) fn read(bytes: &[u8], info: Option<&StreamInfo>) -> Result<(FrameHeader, ChannelMode), Error> {
        let b = |i: usize| bytes.get(i).copied().ok_or(Error::Truncated);
        if b(0)? != 0xFF || b(1)? & 0xFE != 0xF8 {
            return Err(Error::Invalid("no frame sync code"));
        }
        let variable = b(1)? & 1 != 0;
        let (bs_code, sr_code) = (b(2)? >> 4, b(2)? & 15);
        let (ch_code, bits_code) = (b(3)? >> 4, (b(3)? >> 1) & 7);
        if b(3)? & 1 != 0 {
            return Err(Error::Invalid("reserved frame header bit set"));
        }
        // The coded number: UTF-8-like, 1 to 7 bytes (up to 36 bits).
        let first = b(4)?;
        let extra = first.leading_ones() as usize;
        let (mut number, extra) = match extra {
            0 => (first as u64, 0),
            1 | 8 => return Err(Error::Invalid("coded number")),
            n => ((first as u64) & (0x7F >> n), n - 1),
        };
        for i in 0..extra {
            let c = b(5 + i)?;
            if c & 0xC0 != 0x80 {
                return Err(Error::Invalid("coded number"));
            }
            number = number << 6 | (c & 0x3F) as u64;
        }
        if !variable && extra > 5 {
            return Err(Error::Invalid("frame number over 31 bits"));
        }
        let mut pos = 5 + extra;
        let block_size = match bs_code {
            0 => return Err(Error::Invalid("reserved block size")),
            1 => 192,
            2..=5 => 576 << (bs_code - 2),
            6 => {
                pos += 1;
                b(pos - 1)? as u32 + 1
            }
            7 => {
                pos += 2;
                ((b(pos - 2)? as u32) << 8 | b(pos - 1)? as u32) + 1
            }
            _ => 256 << (bs_code - 8),
        };
        let sample_rate = match sr_code {
            0 => info.map(|i| i.sample_rate).filter(|&r| r != 0),
            1 => Some(88200),
            2 => Some(176400),
            3 => Some(192000),
            4 => Some(8000),
            5 => Some(16000),
            6 => Some(22050),
            7 => Some(24000),
            8 => Some(32000),
            9 => Some(44100),
            10 => Some(48000),
            11 => Some(96000),
            12 => {
                pos += 1;
                Some(b(pos - 1)? as u32 * 1000)
            }
            13 | 14 => {
                pos += 2;
                let v = (b(pos - 2)? as u32) << 8 | b(pos - 1)? as u32;
                Some(if sr_code == 13 { v } else { v * 10 })
            }
            _ => return Err(Error::Invalid("sample rate code 15")),
        };
        let (channels, mode) = match ch_code {
            0..=7 => (ch_code + 1, ChannelMode::Independent),
            8 => (2, ChannelMode::LeftSide),
            9 => (2, ChannelMode::RightSide),
            10 => (2, ChannelMode::MidSide),
            _ => return Err(Error::Invalid("reserved channel assignment")),
        };
        let bits = match bits_code {
            0 => info.map(|i| i.bits_per_sample).filter(|&b| b != 0),
            1 => Some(8),
            2 => Some(12),
            3 => return Err(Error::Invalid("reserved bits per sample")),
            4 => Some(16),
            5 => Some(20),
            6 => Some(24),
            _ => Some(32),
        };
        if b(pos)? != crc8(&bytes[..pos]) && CHECKED {
            return Err(Error::Invalid("frame header CRC-8 mismatch"));
        }
        let header = FrameHeader { block_size, sample_rate, channels, bits, variable, number, header_len: pos + 1 };
        Ok((header, mode))
    }
}
