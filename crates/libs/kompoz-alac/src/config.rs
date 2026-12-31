//! The magic cookie: `ALACSpecificConfig`, 24 big-endian bytes, as the containers hold it.

use crate::Error;

/// The largest frame length taken (Apple's encoder writes 4096; the format's field is 32 bits): what the decoder's
/// buffers may grow to, per channel.
const MAX_FRAME_LENGTH: u32 = 1 << 20;

/// A stream's `ALACSpecificConfig` (its magic cookie).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct AlacConfig {
    /// The samples (per channel) of a frame; a partial frame says its own, fewer.
    pub frame_length: u32,
    /// The version of the format the stream needs (0).
    pub compatible_version: u8,
    /// 16, 20, 24 or 32.
    pub bit_depth: u8,
    /// The Rice coder's tuning: its history multiplier (`pb`, 40), initial history (`mb`, 10) and parameter limit
    /// (`kb`, 14).
    pub pb: u8,
    pub mb: u8,
    pub kb: u8,
    /// 1 to 8.
    pub channels: u8,
    /// (Unused by decoding: 255.)
    pub max_run: u16,
    /// The largest packet in bytes (0: unknown).
    pub max_frame_bytes: u32,
    /// The average bitrate in bits per second (0: unknown).
    pub avg_bit_rate: u32,
    pub sample_rate: u32,
}

fn be32(b: &[u8], at: usize) -> u32 {
    u32::from_be_bytes([b[at], b[at + 1], b[at + 2], b[at + 3]])
}

impl AlacConfig {
    /// The cookie's 24 bytes read, checked.
    fn of(b: &[u8]) -> Result<AlacConfig, Error> {
        if b.len() < 24 {
            return Err(Error::Truncated);
        }
        let c = AlacConfig {
            frame_length: be32(b, 0),
            compatible_version: b[4],
            bit_depth: b[5],
            pb: b[6],
            mb: b[7],
            kb: b[8],
            channels: b[9],
            max_run: u16::from_be_bytes([b[10], b[11]]),
            max_frame_bytes: be32(b, 12),
            avg_bit_rate: be32(b, 16),
            sample_rate: be32(b, 20),
        };
        if c.compatible_version != 0 {
            return Err(Error::Unsupported("a cookie of a later version"));
        }
        if c.frame_length == 0 || c.frame_length > MAX_FRAME_LENGTH {
            return Err(Error::Invalid("frame length"));
        }
        if !matches!(c.bit_depth, 16 | 20 | 24 | 32) {
            return Err(Error::Unsupported("bit depth"));
        }
        if !(1..=8).contains(&c.channels) {
            return Err(Error::Unsupported("channel count"));
        }
        if c.kb > 31 {
            return Err(Error::Invalid("Rice parameter limit"));
        }
        Ok(c)
    }

    /// The magic cookie as a container holds it: the 24-byte `ALACSpecificConfig` alone (Matroska's
    /// `CodecPrivate`, CAF's `kuki`; an `ALACChannelLayoutInfo` after it is passed over), with a 4-byte version and
    /// flags before it, as a whole `alac` atom (MP4's, inside its sample entry: size, `alac`, version and flags,
    /// the config), or wrapped as QuickTime's `wave` atom holds it (`frma`, then the `alac` atom).
    pub fn parse(cookie: &[u8]) -> Result<AlacConfig, Error> {
        // (an `alac` atom: at the start, or inside a `wave` atom or a sample entry, after `frma`)
        let mut found = None;
        let mut i = 4;
        while i + 4 <= cookie.len() {
            if &cookie[i..i + 4] == b"alac" {
                let size = be32(cookie, i - 4) as usize;
                if size >= 36 && cookie.len() >= i + 32 {
                    match AlacConfig::of(&cookie[i + 8..i + 32]) {
                        Ok(c) => return Ok(c),
                        Err(e) => found = found.or(Some(e)),
                    }
                }
            }
            i += 1;
        }
        if cookie.len() >= 28 && cookie[..4] == [0; 4] {
            return AlacConfig::of(&cookie[4..]);
        }
        match AlacConfig::of(cookie) {
            Ok(c) => Ok(c),
            Err(e) => Err(found.unwrap_or(e)),
        }
    }

    /// The cookie as its 24 bytes.
    pub fn to_bytes(&self) -> [u8; 24] {
        let mut b = [0u8; 24];
        b[..4].copy_from_slice(&self.frame_length.to_be_bytes());
        b[4] = self.compatible_version;
        b[5] = self.bit_depth;
        b[6] = self.pb;
        b[7] = self.mb;
        b[8] = self.kb;
        b[9] = self.channels;
        b[10..12].copy_from_slice(&self.max_run.to_be_bytes());
        b[12..16].copy_from_slice(&self.max_frame_bytes.to_be_bytes());
        b[16..20].copy_from_slice(&self.avg_bit_rate.to_be_bytes());
        b[20..24].copy_from_slice(&self.sample_rate.to_be_bytes());
        b
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn config() -> AlacConfig {
        AlacConfig {
            frame_length: 4096,
            compatible_version: 0,
            bit_depth: 16,
            pb: 40,
            mb: 10,
            kb: 14,
            channels: 2,
            max_run: 255,
            max_frame_bytes: 0,
            avg_bit_rate: 0,
            sample_rate: 44100,
        }
    }

    /// Every form a container keeps the cookie in reads as the same config.
    #[test]
    fn every_form_of_the_cookie() {
        let c = config();
        let raw = c.to_bytes();
        let mut versioned = vec![0; 4];
        versioned.extend(raw);
        let mut atom = 36u32.to_be_bytes().to_vec();
        atom.extend(b"alac");
        atom.extend(&versioned);
        let mut wave = 12u32.to_be_bytes().to_vec();
        wave.extend(b"frmaalac");
        wave.extend(&atom);
        wave.extend([0, 0, 0, 8, 0, 0, 0, 0]);
        let mut with_layout = raw.to_vec();
        with_layout.extend([0, 0, 0, 24]);
        with_layout.extend(b"chan");
        with_layout.extend([0; 16]);
        for form in [&raw[..], &versioned, &atom, &wave, &with_layout] {
            assert_eq!(AlacConfig::parse(form), Ok(c));
        }
        assert_eq!(AlacConfig::parse(&raw[..20]), Err(Error::Truncated));
        let mut bad = c;
        bad.bit_depth = 8;
        assert_eq!(AlacConfig::parse(&bad.to_bytes()), Err(Error::Unsupported("bit depth")));
        bad = c;
        bad.frame_length = 0;
        assert!(AlacConfig::parse(&bad.to_bytes()).is_err());
    }
}
