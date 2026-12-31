//! A WavPack block's 32-byte header (`wvpk`) and its flags.

/// Bytes per sample, less one (bits 0 and 1).
pub(crate) const BYTES_STORED: u32 = 3;
pub(crate) const MONO_FLAG: u32 = 4;
pub(crate) const HYBRID_FLAG: u32 = 8;
pub(crate) const JOINT_STEREO: u32 = 0x10;
pub(crate) const FLOAT_DATA: u32 = 0x80;
pub(crate) const INT32_DATA: u32 = 0x100;
pub(crate) const HYBRID_BITRATE: u32 = 0x200;
pub(crate) const HYBRID_BALANCE: u32 = 0x400;
pub(crate) const INITIAL_BLOCK: u32 = 0x800;
pub(crate) const FINAL_BLOCK: u32 = 0x1000;
pub(crate) const SHIFT_LSB: u32 = 13;
pub(crate) const SHIFT_MASK: u32 = 0x1f << SHIFT_LSB;
pub(crate) const SRATE_LSB: u32 = 23;
pub(crate) const SRATE_MASK: u32 = 0xf << SRATE_LSB;
pub(crate) const FALSE_STEREO: u32 = 0x4000_0000;
pub(crate) const DSD_FLAG: u32 = 0x8000_0000;
/// Decoded as one channel: a mono block, or a "false stereo" one (both channels the same, sent once).
pub(crate) const MONO_DATA: u32 = MONO_FLAG | FALSE_STEREO;

/// The sample rates the flags' index names (15: another, said by the block's `ID_SAMPLE_RATE`).
pub(crate) const SAMPLE_RATES: [u32; 15] =
    [6000, 8000, 9600, 11025, 12000, 16000, 22050, 24000, 32000, 44100, 48000, 64000, 88200, 96000, 192000];

/// The oldest and newest stream versions WavPack 4 and 5 write (4.02 to 4.16).
pub(crate) const MIN_VERSION: u16 = 0x402;
pub(crate) const MAX_VERSION: u16 = 0x410;

/// A block's header: the 32 bytes every WavPack 4 and 5 block starts with.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct BlockHeader {
    /// The whole block's length in bytes (its `ckSize` and the 8 bytes before it).
    pub block_size: u32,
    /// The stream version (0x402 to 0x410).
    pub version: u16,
    /// The block's first sample's index in the stream (40 bits).
    pub block_index: u64,
    /// The stream's length in samples, where the block says it (40 bits; none: unknown).
    pub total_samples: Option<u64>,
    /// The samples (per channel) the block holds; 0 for a block of metadata alone.
    pub block_samples: u32,
    pub flags: u32,
    /// The checksum of the block's decoded samples.
    pub crc: u32,
}

impl BlockHeader {
    /// The header at the start of `b`: none where it isn't one (no `wvpk`, a length shorter than a header's or past
    /// WavPack's largest block, 1 MiB).
    pub fn parse(b: &[u8]) -> Option<BlockHeader> {
        if b.len() < 32 || &b[..4] != b"wvpk" {
            return None;
        }
        let u32_at = |i: usize| u32::from_le_bytes([b[i], b[i + 1], b[i + 2], b[i + 3]]);
        let ck_size = u32_at(4);
        if !(24..=(1 << 20)).contains(&ck_size) {
            return None;
        }
        let total_low = u32_at(12);
        let total_samples = (total_low != u32::MAX)
            .then(|| (u64::from(total_low) + (u64::from(b[11]) << 32)).wrapping_sub(u64::from(b[11])));
        Some(BlockHeader {
            block_size: ck_size + 8,
            version: u16::from_le_bytes([b[8], b[9]]),
            block_index: u64::from(u32_at(16)) | (u64::from(b[10]) << 32),
            total_samples,
            block_samples: u32_at(20),
            flags: u32_at(24),
            crc: u32_at(28),
        })
    }

    /// The first block of a sample range (its first channels).
    pub fn initial(&self) -> bool {
        self.flags & INITIAL_BLOCK != 0
    }

    /// The last block of a sample range.
    pub fn is_final(&self) -> bool {
        self.flags & FINAL_BLOCK != 0
    }

    /// One channel (else two: a stereo pair, or a "false stereo" one sent as one).
    pub fn mono(&self) -> bool {
        self.flags & MONO_FLAG != 0
    }

    /// The channels the block decodes to.
    pub fn channels(&self) -> usize {
        if self.mono() { 1 } else { 2 }
    }

    /// The bytes a sample is stored in (1 to 4; floats 4).
    pub fn bytes_per_sample(&self) -> u32 {
        (self.flags & BYTES_STORED) + 1
    }

    /// The sample rate the flags name; none for the code of another rate (15), said in the block's metadata.
    pub fn sample_rate(&self) -> Option<u32> {
        SAMPLE_RATES.get(((self.flags & SRATE_MASK) >> SRATE_LSB) as usize).copied()
    }

    /// 32-bit floats.
    pub fn is_float(&self) -> bool {
        self.flags & FLOAT_DATA != 0
    }

    /// Hybrid (lossy, with an optional correction file).
    pub fn is_hybrid(&self) -> bool {
        self.flags & HYBRID_FLAG != 0
    }

    /// DSD audio (WavPack 5's DSD blocks), not PCM.
    pub fn is_dsd(&self) -> bool {
        self.flags & DSD_FLAG != 0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn headers_are_read_with_their_40_bit_fields() {
        let mut b = b"wvpk".to_vec();
        b.extend(100u32.to_le_bytes());
        b.extend(0x410u16.to_le_bytes());
        b.extend([1, 2]);
        b.extend(7u32.to_le_bytes());
        b.extend(9u32.to_le_bytes());
        b.extend(4096u32.to_le_bytes());
        b.extend((INITIAL_BLOCK | FINAL_BLOCK | 1 | (9 << SRATE_LSB)).to_le_bytes());
        b.extend(0xdead_beefu32.to_le_bytes());
        let h = BlockHeader::parse(&b).unwrap();
        assert_eq!(h.block_size, 108);
        assert_eq!(h.block_index, (1 << 32) | 9);
        assert_eq!(h.total_samples, Some((2 << 32) + 7 - 2));
        assert!(h.initial() && h.is_final() && !h.mono());
        assert_eq!((h.bytes_per_sample(), h.sample_rate()), (2, Some(44100)));
        b[12..16].copy_from_slice(&u32::MAX.to_le_bytes());
        assert_eq!(BlockHeader::parse(&b).unwrap().total_samples, None);
        assert_eq!(BlockHeader::parse(&b[..31]), None);
        b[4..8].copy_from_slice(&3u32.to_le_bytes());
        assert_eq!(BlockHeader::parse(&b), None);
    }
}
