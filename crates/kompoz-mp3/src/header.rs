//! The 4-byte frame header every MPEG audio frame starts with (ISO/IEC 11172-3 2.4.2.3, extended to the lower
//! sampling rates by ISO/IEC 13818-3 and to MPEG-2.5's by its de facto definition).

/// The MPEG version of a frame: which standard (and so which sampling rates) it follows.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Hash)]
pub enum Version {
    /// MPEG-1 (ISO/IEC 11172-3): 32, 44.1 and 48 kHz.
    Mpeg1,
    /// MPEG-2's lower sampling frequencies (ISO/IEC 13818-3, "LSF"): 16, 22.05 and 24 kHz.
    Mpeg2,
    /// MPEG-2.5 (an extension outside the standards, made by Fraunhofer IIS): 8, 11.025 and 12 kHz.
    Mpeg25,
}

/// A frame's channel mode.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Hash)]
pub enum Mode {
    /// Two channels coded separately.
    Stereo,
    /// Two channels with joint coding (mid/side or intensity stereo in Layer III, intensity stereo above a bound
    /// in Layers I and II), as the header's mode extension says.
    JointStereo,
    /// Two independent mono channels (two programs, such as two languages).
    DualChannel,
    /// One channel.
    Mono,
}

/// A frame header's fields.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Hash)]
pub struct FrameHeader {
    /// The MPEG version.
    pub version: Version,
    /// The layer: 1, 2 or 3.
    pub layer: u8,
    /// The bitrate in kbit/s; 0 for a free-format stream (a constant bitrate the header doesn't name).
    pub bitrate_kbps: u32,
    /// The sampling rate in Hz.
    pub sample_rate: u32,
    /// The number of channels: 1 or 2.
    pub channels: u8,
    /// The channel mode.
    pub mode: Mode,
    /// The joint stereo mode extension (Layer III: bit 1 mid/side, bit 0 intensity stereo; Layers I and II: the
    /// intensity stereo bound, subband `4 * (mode_extension + 1)`); 0 in the other modes.
    pub mode_extension: u8,
    /// Whether the frame has the padding slot (one byte; four in Layer I).
    pub padding: bool,
    /// Whether a CRC-16 of the header and side information follows the header.
    pub crc: bool,
    /// The frame's length in bytes, header included; 0 for free format (unknown from the header alone: see
    /// [`FrameHeader::free_format_len`]).
    pub frame_len: usize,
    /// The number of samples (per channel) the frame decodes to: 384 (Layer I), 1152 (Layer II, and Layer III at
    /// MPEG-1's rates) or 576 (Layer III at MPEG-2's and MPEG-2.5's).
    pub samples: usize,
}

/// Bitrates in kbit/s by index: MPEG-1 Layers I, II and III, then MPEG-2/2.5 Layer I and Layers II and III.
const BITRATES: [[u16; 15]; 5] = [
    [0, 32, 64, 96, 128, 160, 192, 224, 256, 288, 320, 352, 384, 416, 448],
    [0, 32, 48, 56, 64, 80, 96, 112, 128, 160, 192, 224, 256, 320, 384],
    [0, 32, 40, 48, 56, 64, 80, 96, 112, 128, 160, 192, 224, 256, 320],
    [0, 32, 48, 56, 64, 80, 96, 112, 128, 144, 160, 176, 192, 224, 256],
    [0, 8, 16, 24, 32, 40, 48, 56, 64, 80, 96, 112, 128, 144, 160],
];

/// MPEG-1's sampling rates by index (MPEG-2's are half, MPEG-2.5's a quarter).
const SAMPLE_RATES: [u32; 3] = [44100, 48000, 32000];

impl FrameHeader {
    /// Parses the header in the first 4 bytes of `bytes`; `None` if they are not a valid frame header (no sync
    /// word, or a reserved version, layer, bitrate or sampling rate).
    pub fn parse(bytes: &[u8]) -> Option<FrameHeader> {
        let b: [u8; 4] = bytes.get(..4)?.try_into().ok()?;
        let h = u32::from_be_bytes(b);
        if h >> 21 != 0x7ff {
            return None;
        }
        let version = match (h >> 19) & 3 {
            0 => Version::Mpeg25,
            2 => Version::Mpeg2,
            3 => Version::Mpeg1,
            _ => return None,
        };
        let layer = match (h >> 17) & 3 {
            1 => 3,
            2 => 2,
            3 => 1,
            _ => return None,
        };
        let crc = (h >> 16) & 1 == 0;
        let bitrate_index = ((h >> 12) & 15) as usize;
        let rate_index = ((h >> 10) & 3) as usize;
        if bitrate_index == 15 || rate_index == 3 {
            return None;
        }
        let padding = (h >> 9) & 1 != 0;
        let mode = match (h >> 6) & 3 {
            0 => Mode::Stereo,
            1 => Mode::JointStereo,
            2 => Mode::DualChannel,
            _ => Mode::Mono,
        };
        let mode_extension = if mode == Mode::JointStereo { ((h >> 4) & 3) as u8 } else { 0 };
        let row = match (version, layer) {
            (Version::Mpeg1, l) => l as usize - 1,
            (_, 1) => 3,
            _ => 4,
        };
        let bitrate_kbps = BITRATES[row][bitrate_index] as u32;
        let sample_rate = SAMPLE_RATES[rate_index]
            >> match version {
                Version::Mpeg1 => 0,
                Version::Mpeg2 => 1,
                Version::Mpeg25 => 2,
            };
        let lsf = version != Version::Mpeg1;
        let samples = match layer {
            1 => 384,
            2 => 1152,
            _ if lsf => 576,
            _ => 1152,
        };
        let frame_len =
            if bitrate_kbps == 0 { 0 } else { Self::len_for(layer, lsf, bitrate_kbps * 1000, sample_rate, padding) };
        Some(FrameHeader {
            version,
            layer,
            bitrate_kbps,
            sample_rate,
            channels: if mode == Mode::Mono { 1 } else { 2 },
            mode,
            mode_extension,
            padding,
            crc,
            frame_len,
            samples,
        })
    }

    /// A frame's length in bytes at a bitrate in bit/s.
    fn len_for(layer: u8, lsf: bool, bitrate: u32, sample_rate: u32, padding: bool) -> usize {
        let (bitrate, sample_rate) = (bitrate as usize, sample_rate as usize);
        match layer {
            1 => (12 * bitrate / sample_rate + padding as usize) * 4,
            3 if lsf => 72 * bitrate / sample_rate + padding as usize,
            _ => 144 * bitrate / sample_rate + padding as usize,
        }
    }

    /// Whether the frame is MPEG-2 or MPEG-2.5 (the lower sampling frequencies).
    pub fn is_lsf(&self) -> bool {
        self.version != Version::Mpeg1
    }

    /// The length of the side information of a Layer III frame (after the header and the CRC); 0 for the other
    /// layers.
    pub fn side_info_len(&self) -> usize {
        match (self.layer, self.is_lsf(), self.channels) {
            (3, false, 1) => 17,
            (3, false, _) => 32,
            (3, true, 1) => 9,
            (3, true, _) => 17,
            _ => 0,
        }
    }

    /// The length of a free-format frame starting at `data[0]`: the distance to the next header of the same
    /// stream (same version, layer, sampling rate and mode, free format too), checked by the header after that
    /// where `data` holds one; `None` if the header is not free format or no next header is found.
    pub fn free_format_len(data: &[u8]) -> Option<usize> {
        let first = FrameHeader::parse(data)?;
        if first.bitrate_kbps != 0 {
            return None;
        }
        let same = |at: usize| -> bool {
            data.get(at..at + 4).is_some_and(|b| {
                b[0] == data[0]
                    && (b[1] & !1) == (data[1] & !1)
                    && (b[2] & 0xfc) == (data[2] & 0xfc)
                    && (b[3] & 0xc0) == (data[3] & 0xc0)
            })
        };
        // A frame holds at least its header, CRC and side information; Layer I's length is a multiple of 4.
        let min = 4 + first.side_info_len() + 2 * first.crc as usize;
        let mut at = min.max(5);
        while at + 4 <= data.len() {
            if same(at) {
                // The length without padding, as the next frame's own (padded or not) gives the one after it.
                let slot = if first.layer == 1 { 4 } else { 1 };
                let base = at - if first.padding { slot } else { 0 };
                let next_pad = data[at + 2] & 2 != 0;
                let next = at + base + if next_pad { slot } else { 0 };
                if next + 4 > data.len() || same(next) {
                    return Some(at);
                }
            }
            at += 1;
        }
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_common_headers() {
        // MPEG-1 Layer III, 128 kbit/s, 44.1 kHz, joint stereo, no CRC.
        let h = FrameHeader::parse(&[0xff, 0xfb, 0x90, 0x64]).unwrap();
        assert_eq!(h.version, Version::Mpeg1);
        assert_eq!(h.layer, 3);
        assert_eq!(h.bitrate_kbps, 128);
        assert_eq!(h.sample_rate, 44100);
        assert_eq!(h.mode, Mode::JointStereo);
        assert_eq!(h.frame_len, 417);
        assert_eq!(h.samples, 1152);
        assert!(!h.crc);
        // MPEG-2 Layer III, 64 kbit/s, 22.05 kHz, mono.
        let h = FrameHeader::parse(&[0xff, 0xf3, 0x80, 0xc0]).unwrap();
        assert_eq!(h.version, Version::Mpeg2);
        assert_eq!(h.sample_rate, 22050);
        assert_eq!(h.channels, 1);
        assert_eq!(h.frame_len, 72 * 64000 / 22050);
        assert_eq!(h.samples, 576);
        assert!(FrameHeader::parse(&[0xff, 0xfb, 0xf0, 0x64]).is_none());
        assert!(FrameHeader::parse(&[0xff, 0xfb, 0x9c, 0x64]).is_none());
        assert!(FrameHeader::parse(&[0xff, 0xf9, 0x90, 0x64]).is_none());
        assert!(FrameHeader::parse(&[0xff, 0xfb]).is_none());
    }
}
