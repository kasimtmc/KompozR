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
mod theora_id;

pub use decoder::{DecodedFrame, SoftwareVideoDecoder, dynamic_of_t35};
pub use presenter::{
    CodedSource, PresentationClock, PresenterEvent, SoftwareVideo, SoftwareVideoStats, SourceNext, WallClock,
};
pub use session::{SoftwareEngine, SourceOpener, decode_frame, key_frame_near, pump, tracks_of};

use crate::types::ExtensionRendererMode;
use theora_id::TheoraId;
// (stage 20) The codecs and their stream layout are the media-codecs unit's contract's (kompoz-media-codec), named
// here as before.
pub use kompoz_media_codec::{StreamLayout, VideoCodec, xiph_lace, xiph_unlace};
pub use kompoz_video::software::StreamHints;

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

/// Whether the platform's decoders or ours show a video of `codec` (a MIME type) under `mode`, the platform's
/// decoding it or not (`platform`): true for ours.
pub fn uses_ours(mode: ExtensionRendererMode, mime: &str, platform: bool) -> bool {
    mode.uses_ours(platform, VideoCodec::of_mime(mime).is_some_and(VideoCodec::decodes))
}

/// Whether KompozR decodes a video of a MIME type itself (a track's `playable` where the platform doesn't).
pub fn decodes_mime(mime: &str) -> bool {
    VideoCodec::of_mime(mime).is_some_and(VideoCodec::decodes)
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
) -> Option<kompoz_video::VideoColor> {
    stream_headers(codec, config, key_frame).map(|(_, color)| color.color(hints, height))
}

/// A stream's layout and colours as its headers say: VP8's, VP9's and Theora's read here, AV1's by its codec
/// library.
fn stream_headers(
    codec: VideoCodec,
    config: &[u8],
    key_frame: &[u8],
) -> Option<(StreamLayout, kompoz_video::software::BitstreamColor)> {
    use kompoz_video::software::BitstreamColor;
    let color = |h273, full_range, chroma_siting| BitstreamColor { h273, full_range, chroma_siting, hdr: None };
    match codec {
        // (VP8: BT.601's matrix, limited range, as kompoz-vpx's decoder takes every stream)
        VideoCodec::Vp8 => Some((
            StreamLayout { bit_depth: 8, chroma_shift: (1, 1), monochrome: false, rgb: false },
            color((2, 2, 5), false, None),
        )),
        VideoCodec::Vp9 => vp9_headers(key_frame).map(|(layout, h273, full)| (layout, color(h273, full, None))),
        // (its three headers, Xiph-laced: the identification header says the layout and colour space; chroma centred,
        // limited range, as the specification says)
        VideoCodec::Theora => {
            let id = xiph_unlace(config).filter(|h| h.len() == 3).and_then(|h| TheoraId::parse(h[0]))?;
            let chroma_shift = id.chroma_shift;
            let siting = kompoz_video::ChromaSiting {
                horizontal_center: chroma_shift.0 == 1,
                vertical_top: chroma_shift.1 != 1,
            };
            Some((
                StreamLayout { bit_depth: 8, chroma_shift, monochrome: false, rgb: false },
                color(id.h273(), false, Some(siting)),
            ))
        }
        // (AV1's sequence header, read by its codec library: where none is linked, not read here)
        VideoCodec::Av1 => kompoz_media_codec::stream_headers(codec, config, key_frame),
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

#[cfg(test)]
mod tests;
