//! (stage 18) KompozR's own video decoders in the player: `kompoz-av1`'s AV1, `kompoz-vpx`'s VP8 and VP9 and
//! `kompoz-theora`'s Theora, where the platform has no decoder for a picture (or the app prefers ours:
//! [`ExtensionRendererMode`](crate::ExtensionRendererMode)), once for every platform's engine:
//!
//! - [`VideoCodec`]: the codecs, what they are called by each platform, whether a compressed frame is a key frame.
//! - [`SoftwareVideoDecoder`]: one decoder over the three crates, coded frames in, [`GpuVideoFrame`]s out (the
//!   decoder's pooled planes, not copied: kompoz-graphics' `video::software` adapter).
//! - [`demux`]: a file's coded video frames where the platform hands none over (Matroska and WebM, MP4 and
//!   QuickTime, Ogg, IVF), with their times, key frames and seeks.
//! - [`SoftwareVideo`]: a decoding thread that shows each frame on a session's [`VideoOutput`] when the session's
//!   clock reaches it, as an engine's own picture would be (the platform's sound and clock, our picture): seeks
//!   (flush, from the key frame before, the frames before the target decoded and not shown), frames dropped when
//!   late, a stream decoded no faster than it is shown (a few frames ahead), each frame's buffer back in the
//!   decoder's pool as soon as the renderer is done with it.
//! - [`SoftwareEngine`]: a whole engine of ours where the platform can't open a container at all (the headless
//!   platform; the web's, macOS's and Windows' fallback for an Ogg or a WebM): our demuxing, our decoders, a clock of
//!   its own; the picture only (KompozR has no audio decoders of its own: such a media's sound tracks are listed
//!   as not playable).
//!
//! Engines whose platform decodes and syncs everything itself use only the decoder: Linux's GStreamer engine
//! registers it as GStreamer elements, Windows' as a Media Foundation transform.

mod decoder;
pub mod demux;
mod presenter;
mod session;
pub mod sound;

pub use decoder::{DecodedFrame, SoftwareVideoDecoder, dynamic_of_t35};
pub use presenter::{
    CodedSource, PresentationClock, PresenterEvent, SoftwareVideo, SoftwareVideoStats, SourceNext, WallClock,
};
pub use session::{SoftwareEngine, SourceOpener, decode_frame, pump, tracks_of};

use crate::types::ExtensionRendererMode;
pub use kompoz_graphics::video::software::StreamHints;

/// A coded video frame: what a demuxer (ours, or the platform's sample reader) gives a decoder.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct CodedFrame {
    /// When it is shown, in microseconds of the media's time.
    pub pts_us: i64,
    /// Whether decoding may start with it (a key frame).
    pub key: bool,
    pub data: Vec<u8>,
    /// (stage 18) An ITU-T T.35 message carried beside the frame (from its country code on): WebM's
    /// BlockAdditional of type 4, VP9's HDR10+. The decoder gives its frame the dynamic metadata it holds (HDR10+'s,
    /// or a Dolby Vision RPU's level 1) where the bitstream carries none.
    pub t35: Option<Vec<u8>>,
}

/// A video codec KompozR decodes itself.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum VideoCodec {
    Av1,
    Vp9,
    Vp8,
    Theora,
}

impl VideoCodec {
    /// Every codec, whether this build decodes it or not.
    pub const ALL: [VideoCodec; 4] = [VideoCodec::Av1, VideoCodec::Vp9, VideoCodec::Vp8, VideoCodec::Theora];

    /// Its MIME type as Android and Media3 name it.
    pub fn mime(self) -> &'static str {
        match self {
            VideoCodec::Av1 => "video/av01",
            VideoCodec::Vp9 => "video/x-vnd.on2.vp9",
            VideoCodec::Vp8 => "video/x-vnd.on2.vp8",
            VideoCodec::Theora => "video/theora",
        }
    }

    /// The codec of an Android / Media3 MIME type (as [`codec_mime`](crate::codec_mime) names them; GStreamer's
    /// caps names too).
    pub fn of_mime(mime: &str) -> Option<VideoCodec> {
        let mime = mime.split([';', ',']).next().unwrap_or("").trim().to_ascii_lowercase();
        Some(match mime.as_str() {
            "video/av01" | "video/av1" | "video/x-av1" => VideoCodec::Av1,
            "video/x-vnd.on2.vp9" | "video/vp9" | "video/x-vp9" => VideoCodec::Vp9,
            "video/x-vnd.on2.vp8" | "video/vp8" | "video/x-vp8" => VideoCodec::Vp8,
            "video/theora" | "video/x-theora" => VideoCodec::Theora,
            _ => return None,
        })
    }

    /// The codec of a Matroska `CodecID`.
    pub fn of_matroska(id: &str) -> Option<VideoCodec> {
        Some(match id {
            "V_AV1" => VideoCodec::Av1,
            "V_VP9" => VideoCodec::Vp9,
            "V_VP8" => VideoCodec::Vp8,
            "V_THEORA" => VideoCodec::Theora,
            _ => return None,
        })
    }

    /// The codec of an MP4 sample entry or an IVF / Media Foundation FourCC.
    pub fn of_fourcc(fourcc: &[u8; 4]) -> Option<VideoCodec> {
        Some(match fourcc {
            // (`dav1`: Dolby Vision profile 10, its AV1 base layer)
            b"av01" | b"AV01" | b"dav1" => VideoCodec::Av1,
            b"vp09" | b"VP90" => VideoCodec::Vp9,
            b"vp08" | b"VP80" => VideoCodec::Vp8,
            _ => return None,
        })
    }

    /// Whether this build of KompozR decodes it (kompoz-media-engine's `av1`, `vpx` and `theora` features, all on by
    /// default).
    pub fn decodes(self) -> bool {
        match self {
            VideoCodec::Av1 => cfg!(feature = "av1"),
            VideoCodec::Vp9 | VideoCodec::Vp8 => cfg!(feature = "vpx"),
            VideoCodec::Theora => cfg!(feature = "theora"),
        }
    }

    /// Whether a coded frame of this codec is a key frame (decoding may start with it), from its first bytes: for
    /// containers that don't say (IVF; MP4 without a sync sample table says every sample is one).
    pub fn is_key_frame(self, data: &[u8]) -> bool {
        match self {
            // (RFC 6386 9.1: the frame tag's lowest bit, 0 for a key frame)
            VideoCodec::Vp8 => data.first().is_some_and(|b| b & 1 == 0),
            VideoCodec::Vp9 => vp9_is_key_frame(data),
            VideoCodec::Av1 => av1_has_sequence_header(data),
            // (Theora I 7.1: a data packet (top bit 0) whose next bit is 0)
            VideoCodec::Theora => data.first().is_some_and(|b| b & 0xC0 == 0),
        }
    }
}

/// Whether the platform's decoders or ours show a video of `codec` (a MIME type) under `mode`, the platform's
/// decoding it or not (`platform`): true for ours.
pub fn uses_ours(mode: ExtensionRendererMode, mime: &str, platform: bool) -> bool {
    mode.uses_ours(platform, VideoCodec::of_mime(mime).is_some_and(VideoCodec::decodes))
}

/// Whether KompozR decodes a video of a MIME type itself (a track's `playable` where the platform doesn't).
pub fn decodes_mime(mime: &str) -> bool {
    VideoCodec::of_mime(mime).is_some_and(VideoCodec::decodes)
}

/// VP9's uncompressed header (VP9 bitstream 6.2): frame marker, profile, show_existing_frame, frame_type (0: key).
fn vp9_is_key_frame(data: &[u8]) -> bool {
    let Some(&b) = data.first() else { return false };
    let mut bit = 7i32;
    let mut read = || {
        let v = (b >> bit) & 1;
        bit -= 1;
        v
    };
    if read() != 1 || read() != 0 {
        return false;
    }
    let profile = read() | (read() << 1);
    if profile == 3 && read() != 0 {
        return false;
    }
    if read() == 1 {
        // (show_existing_frame: an earlier frame shown again)
        return false;
    }
    read() == 0
}

/// (stage 18) What a stream's pictures are, as its headers say (no decoding): what a platform looks at before
/// handing it to a decoder of its own that may take only some (Windows' VP9 and AV1 decoders: 4:2:0 at 8 or 10 bits).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct StreamLayout {
    /// 8, 10 or 12.
    pub bit_depth: u8,
    /// Chroma's subsampling, log2 across and down: (1, 1) 4:2:0, (1, 0) 4:2:2, (0, 1) 4:4:0, (0, 0) 4:4:4.
    pub chroma_shift: (u8, u8),
    /// Luma alone.
    pub monochrome: bool,
    /// G, B, R planes (VP9's sRGB colour space, AV1's identity matrix), not Y'CbCr.
    pub rgb: bool,
}

/// (stage 18) The layout of a stream of `codec` from its decoder's `config` (AV1's `av1C`, Theora's headers) and its
/// first key frame: none where they don't say.
pub fn stream_layout(codec: VideoCodec, config: &[u8], key_frame: &[u8]) -> Option<StreamLayout> {
    stream_headers(codec, config, key_frame).map(|(layout, _)| layout)
}

/// (stage 18) The colours a stream's frames are, `height` high, from its headers (`config` and its first key frame,
/// as [`stream_layout`] reads them: no decoding) and what its container says (`hints`): what KompozR's decoder of it
/// shows them in — for a platform's decoder of the same stream whose frames say less (Windows' AV1 and VP9 decoders
/// say no chroma siting, VP9's no matrix). None where the headers aren't read here.
pub fn stream_color(
    codec: VideoCodec,
    config: &[u8],
    key_frame: &[u8],
    hints: &StreamHints,
    height: i32,
) -> Option<kompoz_graphics::video::VideoColor> {
    stream_headers(codec, config, key_frame).map(|(_, color)| color.color(hints, height))
}

/// A stream's layout and colours as its headers say.
fn stream_headers(
    codec: VideoCodec,
    config: &[u8],
    key_frame: &[u8],
) -> Option<(StreamLayout, kompoz_graphics::video::software::BitstreamColor)> {
    use kompoz_graphics::video::ChromaSiting;
    use kompoz_graphics::video::software::BitstreamColor;
    let color = |h273, full_range, chroma_siting| BitstreamColor { h273, full_range, chroma_siting, hdr: None };
    match codec {
        // (VP8: BT.601's matrix, limited range, as kompoz-vpx's decoder takes every stream)
        VideoCodec::Vp8 => Some((
            StreamLayout { bit_depth: 8, chroma_shift: (1, 1), monochrome: false, rgb: false },
            color((2, 2, 5), false, None),
        )),
        VideoCodec::Vp9 => vp9_headers(key_frame).map(|(layout, h273, full)| (layout, color(h273, full, None))),
        #[cfg(feature = "av1")]
        VideoCodec::Av1 => {
            // (the key frame's sequence header, else the av1C record's configOBUs, after its 4 bytes)
            let info = kompoz_av1::parse_sequence_header(key_frame)
                .or_else(|_| kompoz_av1::parse_sequence_header(config.get(4..).unwrap_or_default()))
                .ok()?;
            let siting = info
                .color
                .chroma_siting
                .map(|s| ChromaSiting { horizontal_center: s.horizontal_center, vertical_top: !s.vertical_center });
            Some((
                StreamLayout {
                    bit_depth: info.bit_depth,
                    chroma_shift: (info.subsampling.x, info.subsampling.y),
                    monochrome: info.monochrome,
                    rgb: info.color.h273.2 == 0,
                },
                color(info.color.h273, info.color.full_range, siting),
            ))
        }
        #[cfg(feature = "theora")]
        VideoCodec::Theora => {
            // (its three headers, Xiph-laced: the identification header says the layout and colour space; chroma
            // centred, limited range, as the specification says)
            let headers = xiph_unlace(config).filter(|h| h.len() == 3)?;
            let decoder = kompoz_theora::TheoraDecoder::new(headers).ok()?;
            let info = decoder.info();
            let chroma_shift = info.pixel_format.chroma_shift();
            let siting = ChromaSiting { horizontal_center: chroma_shift.0 == 1, vertical_top: chroma_shift.1 != 1 };
            Some((
                StreamLayout { bit_depth: 8, chroma_shift, monochrome: false, rgb: false },
                color(info.color_space.h273(), false, Some(siting)),
            ))
        }
        #[allow(unreachable_patterns)]
        _ => {
            let _ = config;
            None
        }
    }
}

/// A VP9 key frame's colour configuration (VP9 bitstream 6.2: the uncompressed header's color_config): its layout,
/// H.273's code points of its colour space (the matrix: VP9 says no primaries or transfer) and its range; none for
/// other frames.
fn vp9_headers(data: &[u8]) -> Option<(StreamLayout, (u8, u8, u8), bool)> {
    let mut at = 0usize;
    let mut read = |n: usize| -> Option<u32> {
        let mut v = 0;
        for _ in 0..n {
            let byte = *data.get(at / 8)?;
            v = (v << 1) | u32::from((byte >> (7 - at % 8)) & 1);
            at += 1;
        }
        Some(v)
    };
    if read(2)? != 2 {
        return None;
    }
    let profile = read(1)? | (read(1)? << 1);
    if profile == 3 && read(1)? != 0 {
        return None;
    }
    // (show_existing_frame, then frame_type: 0 a key frame; show_frame, error_resilient_mode; the sync code)
    if read(1)? != 0 || read(1)? != 0 {
        return None;
    }
    read(2)?;
    if read(24)? != 0x49_83_42 {
        return None;
    }
    let bit_depth = if profile >= 2 { if read(1)? == 1 { 12 } else { 10 } } else { 8 };
    // (color_space 7: sRGB, G, B, R planes, 4:4:4, full range)
    let space = read(3)?;
    let rgb = space == 7;
    let (chroma_shift, full) = if rgb {
        ((0, 0), true)
    } else {
        let full = read(1)? == 1;
        (if profile == 1 || profile == 3 { (read(1)? as u8, read(1)? as u8) } else { (1, 1) }, full)
    };
    // (as kompoz-vpx's decoder names them: CS_BT_601, BT_709, SMPTE_170, SMPTE_240, BT_2020, sRGB)
    let h273 = match space {
        1 => (2, 2, 5),
        2 => (2, 2, 1),
        3 => (2, 2, 6),
        4 => (2, 2, 7),
        5 => (2, 2, 9),
        7 => (1, 13, 0),
        _ => (2, 2, 2),
    };
    Some((StreamLayout { bit_depth, chroma_shift, monochrome: false, rgb }, h273, full))
}

/// Whether an AV1 temporal unit carries a sequence header (what an encoder puts before each key frame, where
/// decoding can start): its OBUs walked (AV1 5.3, low-overhead format).
fn av1_has_sequence_header(mut data: &[u8]) -> bool {
    for _ in 0..16 {
        let Some(&header) = data.first() else { return false };
        let kind = (header >> 3) & 0xF;
        if kind == 1 {
            return true;
        }
        let mut at = 1 + usize::from(header & 4 != 0);
        if header & 2 == 0 {
            // (no size: the last OBU)
            return false;
        }
        let mut size = 0u64;
        for i in 0..8 {
            let Some(&b) = data.get(at) else { return false };
            at += 1;
            size |= u64::from(b & 0x7F) << (7 * i);
            if b & 0x80 == 0 {
                break;
            }
        }
        let Some(rest) = usize::try_from(size).ok().and_then(|s| data.get(at.checked_add(s)?..)) else {
            return false;
        };
        data = rest;
    }
    false
}

/// Xiph lacing (Matroska's Theora and Vorbis `CodecPrivate`): a count less one, the sizes of all but the last as
/// runs of 255 and a rest, then the packets.
pub fn xiph_unlace(data: &[u8]) -> Option<Vec<&[u8]>> {
    let count = usize::from(*data.first()?) + 1;
    let mut at = 1;
    let mut sizes = Vec::with_capacity(count);
    for _ in 1..count {
        let mut size = 0usize;
        loop {
            let b = *data.get(at)?;
            at += 1;
            size = size.checked_add(usize::from(b))?;
            if b != 255 {
                break;
            }
        }
        sizes.push(size);
    }
    let mut out = Vec::with_capacity(count);
    for size in sizes {
        out.push(data.get(at..at.checked_add(size)?)?);
        at += size;
    }
    out.push(data.get(at..)?);
    Some(out)
}

/// Packets put together with Xiph lacing (what [`xiph_unlace`] takes apart).
pub fn xiph_lace(packets: &[&[u8]]) -> Vec<u8> {
    let mut out = vec![packets.len().saturating_sub(1) as u8];
    for p in &packets[..packets.len().saturating_sub(1)] {
        out.extend(std::iter::repeat_n(255u8, p.len() / 255));
        out.push((p.len() % 255) as u8);
    }
    for p in packets {
        out.extend_from_slice(p);
    }
    out
}

#[cfg(test)]
mod tests;
