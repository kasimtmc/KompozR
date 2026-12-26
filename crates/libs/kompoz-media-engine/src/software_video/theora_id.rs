//! (stage 20) Theora's identification header as its Ogg mapping and its stream's layout need it (the specification's
//! 6.2): the picture's size, the frame rate, the pixels' aspect, the colour space and pixel format, the granule
//! positions' key frame shift — read here, the container's part, with no decoder (what decodes Theora is its codec
//! library's, `kompoz-media-codec-theora`).

/// The identification header's fields a container and a stream's layout need.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct TheoraId {
    /// The specification's version (3.2.x).
    pub(crate) version: (u8, u8, u8),
    /// The picture region's size (what is shown of the coded frame).
    pub(crate) picture_width: u32,
    pub(crate) picture_height: u32,
    /// Frames a second: numerator, denominator (neither zero).
    pub(crate) frame_rate: (u32, u32),
    /// The pixels' aspect (0, 0: unsaid).
    pub(crate) pixel_aspect: (u32, u32),
    /// The colour space's code (0 unsaid, 1 BT.470M, 2 BT.470BG).
    pub(crate) color_space: u8,
    /// Chroma's subsampling, log2 across and down (4:2:0, 4:2:2 or 4:4:4).
    pub(crate) chroma_shift: (u8, u8),
    /// The granule position's bits for the frames since the last key frame.
    pub(crate) keyframe_granule_shift: u8,
}

impl TheoraId {
    /// The header's fields (none: not a Theora 3.2 identification header, or one whose values can't be).
    pub(crate) fn parse(packet: &[u8]) -> Option<TheoraId> {
        if packet.len() < 42 || !packet.starts_with(b"\x80theora") {
            return None;
        }
        let b = |at: usize, n: usize| packet[at..at + n].iter().fold(0u32, |v, &x| (v << 8) | u32::from(x));
        let version = (packet[7], packet[8], packet[9]);
        if version.0 != 3 || version.1 != 2 {
            return None;
        }
        let (fmbw, fmbh) = (b(10, 2), b(12, 2));
        let (picture_width, picture_height) = (b(14, 3), b(17, 3));
        let (picture_x, picture_y) = (b(20, 1), b(21, 1));
        let frame_rate = (b(22, 4), b(26, 4));
        let pixel_aspect = (b(30, 3), b(33, 3));
        let color_space = packet[36];
        // (QUAL 6 bits, KFGSHIFT 5, PF 2, reserved 3: bytes 40 and 41)
        let keyframe_granule_shift = ((packet[40] & 3) << 3) | (packet[41] >> 5);
        let chroma_shift = match (packet[41] >> 3) & 3 {
            0 => (1, 1),
            2 => (1, 0),
            3 => (0, 0),
            _ => return None,
        };
        if fmbw == 0
            || fmbh == 0
            || picture_width == 0
            || picture_height == 0
            || picture_x + picture_width > fmbw * 16
            || picture_y + picture_height > fmbh * 16
            || frame_rate.0 == 0
            || frame_rate.1 == 0
        {
            return None;
        }
        let pixel_aspect = if pixel_aspect.0 == 0 || pixel_aspect.1 == 0 { (0, 0) } else { pixel_aspect };
        Some(TheoraId {
            version,
            picture_width,
            picture_height,
            frame_rate,
            pixel_aspect,
            color_space,
            chroma_shift,
            keyframe_granule_shift,
        })
    }

    /// H.273's code points of its colours (primaries, transfer, matrix): BT.470M's or BT.470BG's primaries, BT.601's
    /// transfer and matrix — the matrix even where the colour space is unsaid (Theora knows no other one).
    pub(crate) fn h273(&self) -> (u8, u8, u8) {
        match self.color_space {
            1 => (4, 6, 6),
            2 => (5, 6, 6),
            _ => (2, 2, 6),
        }
    }

    /// The frame a granule position names (Theora 3.2.1 and later count from 1); none for a negative one.
    pub(crate) fn granule_frame(&self, granule: i64) -> Option<i64> {
        if granule < 0 {
            return None;
        }
        let shift = u32::from(self.keyframe_granule_shift);
        let count = (granule >> shift) + (granule & ((1i64 << shift) - 1));
        Some(if self.version >= (3, 2, 1) { count - 1 } else { count })
    }
}

/// Whether an Ogg Theora packet is one of its headers (the top bit set, then "theora").
pub(crate) fn is_header_packet(packet: &[u8]) -> bool {
    packet.len() >= 7 && packet[0] & 0x80 != 0 && &packet[1..7] == b"theora"
}

#[cfg(test)]
mod tests {
    use super::*;

    /// An identification header of these fields, as an encoder writes it.
    fn header(w: u32, h: u32, rate: (u32, u32), aspect: (u32, u32), space: u8, shift: u8, pf: u8) -> Vec<u8> {
        let mut p = b"\x80theora".to_vec();
        p.extend([3, 2, 1]);
        let (mbw, mbh) = (w.div_ceil(16), h.div_ceil(16));
        p.extend((mbw as u16).to_be_bytes());
        p.extend((mbh as u16).to_be_bytes());
        p.extend(&w.to_be_bytes()[1..]);
        p.extend(&h.to_be_bytes()[1..]);
        p.extend([0, (mbh * 16 - h) as u8]);
        p.extend(rate.0.to_be_bytes());
        p.extend(rate.1.to_be_bytes());
        p.extend(&aspect.0.to_be_bytes()[1..]);
        p.extend(&aspect.1.to_be_bytes()[1..]);
        p.push(space);
        p.extend([0, 0, 0]);
        // (quality 32, the shift, the pixel format, reserved 0)
        let bits: u16 = (32 << 10) | (u16::from(shift) << 5) | (u16::from(pf) << 3);
        p.extend(bits.to_be_bytes());
        p
    }

    #[test]
    fn the_identification_header_says_what_the_ogg_mapping_needs() {
        let id = TheoraId::parse(&header(160, 90, (30000, 1001), (4, 3), 2, 6, 2)).expect("a header");
        assert_eq!((id.picture_width, id.picture_height), (160, 90));
        assert_eq!((id.frame_rate, id.pixel_aspect), ((30000, 1001), (4, 3)));
        assert_eq!((id.chroma_shift, id.keyframe_granule_shift, id.h273()), ((1, 0), 6, (5, 6, 6)));
        // (3.2.1: frames counted from 1; key frame 3 and 2 frames since it is frame 4)
        assert_eq!(id.granule_frame((3 << 6) | 2), Some(4));
        assert_eq!(id.granule_frame(-1), None);
        let id = TheoraId::parse(&header(64, 64, (25, 1), (0, 1), 0, 31, 0)).expect("a header");
        assert_eq!((id.pixel_aspect, id.chroma_shift, id.h273()), ((0, 0), (1, 1), (2, 2, 6)));
        // (the reserved pixel format, a zero frame rate, a comment header: none)
        assert_eq!(TheoraId::parse(&header(64, 64, (25, 1), (1, 1), 0, 6, 1)), None);
        assert_eq!(TheoraId::parse(&header(64, 64, (0, 1), (1, 1), 0, 6, 0)), None);
        assert_eq!(TheoraId::parse(b"\x81theora\0\0\0\0"), None);
        assert!(is_header_packet(b"\x82theora...") && !is_header_packet(b"\x02theora"));
    }
}
