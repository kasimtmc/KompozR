//! The video codecs KompozR decodes itself, a stream's layout as its headers say, and the decoder a codec library
//! gives the engine.

use kompoz_video::GpuVideoFrame;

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

    /// Whether the program decodes it: whether a codec library of it is linked or added (`kompoz-media-codec-av1`
    /// for AV1, `-vpx` for VP8 and VP9, `-theora` for Theora; [`crate::decodes_video`]).
    pub fn decodes(self) -> bool {
        crate::decodes_video(self)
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

/// A decoded frame, ready for a video output.
#[derive(Debug)]
pub struct DecodedFrame {
    /// When it is shown, in microseconds of the media's time (the coded frame's).
    pub pts_us: i64,
    pub frame: GpuVideoFrame,
}

/// A codec library's decoder of one video stream (made by its [`CodecLibrary::video_decoder`](crate::CodecLibrary)
/// with the stream's configuration and the container's hints, which its frames are shown with): coded frames in,
/// the frames to show out, the decoder's pooled planes not copied. On the engine's decoding thread.
pub trait VideoDecoder: Send {
    /// Decodes a coded frame shown at `pts_us`; the frames it gives (none, one; a decoder on threads gives them a few
    /// frames later, each with its own coded frame's time) appended to `out`.
    fn decode(&mut self, data: &[u8], pts_us: i64, out: &mut Vec<DecodedFrame>) -> Result<(), String>;

    /// The frames still inside the decoder, at the stream's end (one that holds none back gives none).
    fn drain(&mut self, out: &mut Vec<DecodedFrame>) {
        let _ = out;
    }

    /// Forgets the stream so far (a seek): the next coded frame given is a key frame.
    fn reset(&mut self);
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
