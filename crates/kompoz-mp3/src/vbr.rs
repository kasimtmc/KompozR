//! The headers encoders put in a stream's first frame (a frame of silence, or of no audio at all): Xing's (named
//! "Xing" in a VBR stream, "Info" in a CBR one) with LAME's extension after it, and Fraunhofer's VBRI.

use crate::header::FrameHeader;

/// The VBR header of a stream's first frame: what a demuxer needs for the duration, seeking and gapless playback.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct VbrInfo {
    /// The number of frames in the stream (Xing's and VBRI's count; Xing's excludes its own frame).
    pub frames: Option<u32>,
    /// The number of bytes in the stream.
    pub bytes: Option<u32>,
    /// Xing's seek table: entry `i` is the position at `i` percent of the duration, in 1/256ths of the stream's
    /// bytes.
    pub toc: Option<[u8; 100]>,
    /// The samples the encoder put before the audio (LAME's header; 0 without it): a gapless player drops them,
    /// and the decoder's own delay (529 samples for Layer III) after them.
    pub encoder_delay: u16,
    /// The samples the encoder added after the audio to fill the last frame (LAME's header; 0 without it).
    pub encoder_padding: u16,
    /// VBRI's seek table: the byte length of each stretch of frames (in order, so their running sum is the
    /// position at the start of each stretch) and the frames per stretch.
    pub vbri_toc: Option<(Vec<u32>, u32)>,
}

impl VbrInfo {
    /// Parses the Xing/Info (with LAME's extension) or VBRI header in a whole first frame; `None` if it has none.
    pub fn parse(frame: &[u8]) -> Option<VbrInfo> {
        let header = FrameHeader::parse(frame)?;
        if header.layer != 3 {
            return None;
        }
        // Xing's header follows the side information (some encoders put it there with a CRC in between).
        let side = 4 + header.side_info_len();
        for at in [side, side + 2] {
            if let Some(info) = Self::xing(frame, at) {
                return Some(info);
            }
        }
        Self::vbri(frame)
    }

    fn be32(data: &[u8], at: usize) -> Option<u32> {
        Some(u32::from_be_bytes(data.get(at..at + 4)?.try_into().ok()?))
    }

    fn be16(data: &[u8], at: usize) -> Option<u16> {
        Some(u16::from_be_bytes(data.get(at..at + 2)?.try_into().ok()?))
    }

    fn xing(frame: &[u8], at: usize) -> Option<VbrInfo> {
        let tag = frame.get(at..at + 4)?;
        if tag != b"Xing" && tag != b"Info" {
            return None;
        }
        let flags = Self::be32(frame, at + 4)?;
        let mut pos = at + 8;
        let mut info =
            VbrInfo { frames: None, bytes: None, toc: None, encoder_delay: 0, encoder_padding: 0, vbri_toc: None };
        if flags & 1 != 0 {
            info.frames = Some(Self::be32(frame, pos)?);
            pos += 4;
        }
        if flags & 2 != 0 {
            info.bytes = Some(Self::be32(frame, pos)?);
            pos += 4;
        }
        if flags & 4 != 0 {
            info.toc = Some(frame.get(pos..pos + 100)?.try_into().ok()?);
            pos += 100;
        }
        if flags & 8 != 0 {
            pos += 4;
        }
        // LAME's extension: a 9-byte encoder name, then (at 21) the delay and padding, 12 bits each.
        if let Some(name) = frame.get(pos..pos + 4)
            && (name == b"LAME" || name == b"Lavf" || name == b"Lavc" || name == b"L3.9")
            && let Some(d) = frame.get(pos + 21..pos + 24)
        {
            info.encoder_delay = ((d[0] as u16) << 4) | (d[1] as u16 >> 4);
            info.encoder_padding = (((d[1] & 15) as u16) << 8) | d[2] as u16;
        }
        Some(info)
    }

    fn vbri(frame: &[u8]) -> Option<VbrInfo> {
        // Always 32 bytes after the header.
        let at = 36;
        if frame.get(at..at + 4)? != b"VBRI" {
            return None;
        }
        let bytes = Self::be32(frame, at + 10)?;
        let frames = Self::be32(frame, at + 14)?;
        let entries = Self::be16(frame, at + 18)? as usize;
        let scale = Self::be16(frame, at + 20)? as u32;
        let entry_size = Self::be16(frame, at + 22)? as usize;
        let frames_per_entry = Self::be16(frame, at + 24)? as u32;
        if !(1..=4).contains(&entry_size) {
            return None;
        }
        let table = frame.get(at + 26..at + 26 + entries * entry_size)?;
        let toc = table
            .chunks_exact(entry_size)
            .map(|c| c.iter().fold(0u32, |v, &b| (v << 8) | b as u32).wrapping_mul(scale))
            .collect();
        Some(VbrInfo {
            frames: Some(frames),
            bytes: Some(bytes),
            toc: None,
            encoder_delay: 0,
            encoder_padding: 0,
            vbri_toc: Some((toc, frames_per_entry)),
        })
    }
}
