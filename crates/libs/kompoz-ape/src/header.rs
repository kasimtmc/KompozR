//! A file's header: the descriptor and header of version 3.98 and later, the single header before.

use crate::Error;

/// A Monkey's Audio file's header, as [`ApeHeader::parse`] reads it from the file's start.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ApeHeader {
    /// The file's version, times 1000 (3990 for 3.99).
    pub version: u16,
    /// The compression level: 1000 (fast), 2000 (normal), 3000 (high), 4000 (extra high), 5000 (insane).
    pub compression: u16,
    /// The format flags (1: 8-bit, 2: CRC, 4: a peak level stored, 8: 24-bit, 16: the seek table's length stored, 32:
    /// no WAVE header stored).
    pub format_flags: u16,
    pub channels: u16,
    /// Bits per sample.
    pub bits: u16,
    pub sample_rate: u32,
    /// Sample frames in each frame but the last.
    pub blocks_per_frame: u32,
    /// Sample frames in the last frame.
    pub final_frame_blocks: u32,
    pub total_frames: u32,
}

fn u16_at(b: &[u8], at: usize) -> u16 {
    u16::from_le_bytes([b[at], b[at + 1]])
}

fn u32_at(b: &[u8], at: usize) -> u32 {
    u32::from_le_bytes([b[at], b[at + 1], b[at + 2], b[at + 3]])
}

impl ApeHeader {
    /// The header of a file whose bytes from its `MAC ` signature on are `config` (through its header at least:
    /// version 3.98 and later's descriptor and header, the single header of the earlier ones; what follows is not
    /// read).
    pub fn parse(config: &[u8]) -> Result<ApeHeader, Error> {
        if config.len() < 6 {
            return Err(Error::Truncated);
        }
        if &config[..4] != b"MAC " {
            return Err(Error::Invalid("no 'MAC ' signature"));
        }
        let version = u16_at(config, 4);
        if version >= 3980 {
            // (the descriptor: its length and the header's, then the header where the descriptor ends)
            if config.len() < 16 {
                return Err(Error::Truncated);
            }
            let descriptor = u32_at(config, 8) as usize;
            let header = u32_at(config, 12) as usize;
            if descriptor < 52 || header < 24 {
                return Err(Error::Invalid("a descriptor or header too short"));
            }
            let h = descriptor;
            if config.len() < h.saturating_add(24) {
                return Err(Error::Truncated);
            }
            Ok(ApeHeader {
                version,
                compression: u16_at(config, h),
                format_flags: u16_at(config, h + 2),
                blocks_per_frame: u32_at(config, h + 4),
                final_frame_blocks: u32_at(config, h + 8),
                total_frames: u32_at(config, h + 12),
                bits: u16_at(config, h + 16),
                channels: u16_at(config, h + 18),
                sample_rate: u32_at(config, h + 20),
            })
        } else {
            if config.len() < 32 {
                return Err(Error::Truncated);
            }
            let compression = u16_at(config, 6);
            let format_flags = u16_at(config, 8);
            let bits = if format_flags & 1 != 0 {
                8
            } else if format_flags & 8 != 0 {
                24
            } else {
                16
            };
            let blocks_per_frame = if version >= 3950 {
                73728 * 4
            } else if version >= 3900 || (version >= 3800 && compression >= 4000) {
                73728
            } else {
                9216
            };
            Ok(ApeHeader {
                version,
                compression,
                format_flags,
                channels: u16_at(config, 10),
                bits,
                sample_rate: u32_at(config, 12),
                blocks_per_frame,
                final_frame_blocks: u32_at(config, 28),
                total_frames: u32_at(config, 24),
            })
        }
    }
}
