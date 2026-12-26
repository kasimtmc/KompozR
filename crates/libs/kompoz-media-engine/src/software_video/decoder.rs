//! One decoder over the program's codec libraries (the media-codecs unit: kompoz-media-codec-av1, -vpx, -theora):
//! coded frames in (each with its presentation time), the frames to show out as the renderer takes them, the
//! decoders' pooled planes not copied.

use super::{StreamHints, VideoCodec};
pub use kompoz_media_codec::DecodedFrame;
use kompoz_media_codec::VideoDecoder;
use kompoz_video::DynamicHdr;

/// KompozR's decoder of a video stream: its codec library's (`kompoz-media-codec-av1`'s, `-vpx`'s or `-theora`'s),
/// with the dynamic HDR metadata carried beside coded frames given to their pictures.
pub struct SoftwareVideoDecoder {
    codec: VideoCodec,
    inner: Box<dyn VideoDecoder>,
    hints: StreamHints,
    /// (stage 18) The dynamic HDR metadata carried beside coded frames (their T.35 messages), by the time of the
    /// frame they go with, until it is decoded (AV1 gives its frames a few later).
    side: std::collections::VecDeque<(i64, DynamicHdr, bool)>,
    /// Frames not shown since the decoder was made or reset (the first frames after a seek may be decoded from a
    /// stream whose key frame the decoder didn't see: those it refuses are told apart from a stream's damage).
    decoded: u64,
}

impl std::fmt::Debug for SoftwareVideoDecoder {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "SoftwareVideoDecoder({:?})", self.codec)
    }
}

impl SoftwareVideoDecoder {
    /// A decoder of `codec` by its codec library (an error where the program links none): `config` is what the
    /// container keeps for it (Matroska's `CodecPrivate`, MP4's `av1C`: AV1's configuration OBUs; Theora's three
    /// headers, Xiph-laced; nothing for VP8 and VP9); `hints` what the container says of the picture; `threads` how
    /// many it decodes on (0: chosen from the machine; AV1 and VP9 use threads, on the web one).
    pub fn new(codec: VideoCodec, config: &[u8], hints: StreamHints, threads: usize) -> Result<Self, String> {
        // (stage 18) a Dolby Vision stream whose base layer no other decoder shows right (profile 10.0's IPT)
        if let Some(kompoz_video::DolbyVisionPlayback::Unsupported(why)) =
            hints.dolby_vision.map(|dv| dv.playback(false))
        {
            return Err(why.into());
        }
        let inner = kompoz_media_codec::video_decoder(codec, config, &hints, threads)?;
        Ok(SoftwareVideoDecoder { codec, inner, hints, side: Default::default(), decoded: 0 })
    }

    pub fn codec(&self) -> VideoCodec {
        self.codec
    }

    /// What the container says of the picture.
    pub fn hints(&self) -> &StreamHints {
        &self.hints
    }

    /// (stage 18) Decodes a coded frame (as [`decode`](SoftwareVideoDecoder::decode)), the dynamic HDR metadata of
    /// the T.35 message beside it (HDR10+'s, or a Dolby Vision RPU's level 1) given to its picture where the
    /// bitstream gives none.
    pub fn decode_coded(&mut self, coded: &super::CodedFrame, out: &mut Vec<DecodedFrame>) -> Result<(), String> {
        let beside = coded.t35.as_deref().and_then(dynamic_of_t35);
        self.decode_with(&coded.data, coded.pts_us, beside, out)
    }

    /// (stage 18) [`decode`](SoftwareVideoDecoder::decode) of a coded frame whose dynamic HDR metadata came beside
    /// it some other way (`beside`: a platform's demuxer drops Matroska's BlockAdditional, KompozR's container index
    /// reads it), given to the frame decoded of it as [`decode_coded`](SoftwareVideoDecoder::decode_coded) gives its
    /// T.35's.
    pub fn decode_with(
        &mut self,
        data: &[u8],
        pts_us: i64,
        beside: Option<DynamicHdr>,
        out: &mut Vec<DecodedFrame>,
    ) -> Result<(), String> {
        if let Some(d) = beside {
            if self.side.len() >= 64 {
                self.side.pop_front();
            }
            self.side.push_back((pts_us, d, false));
        }
        self.decode(data, pts_us, out)
    }

    /// Gives frames the dynamic metadata carried beside their coded frames (or in their AV1 temporal units: what
    /// the frame shown there has, whatever its picture got), and forgets what was given.
    fn attach_side(&mut self, frames: &mut [DecodedFrame]) {
        if self.side.is_empty() {
            return;
        }
        for f in frames.iter_mut() {
            if let Some(i) = self.side.iter().position(|(pts, _, _)| *pts == f.pts_us) {
                let (_, d, unit) = self.side.remove(i).unwrap_or_default();
                f.frame.dynamic_hdr = if unit { Some(d) } else { f.frame.dynamic_hdr.or(Some(d)) };
            }
        }
        // (a frame never output: no older than the newest given)
        if let Some(last) = frames.iter().map(|f| f.pts_us).max() {
            self.side.retain(|(pts, _, _)| *pts > last);
        }
    }

    /// Decodes a coded frame shown at `pts_us`, the frames it gives (none, one; AV1 and VP9 with threads give them
    /// a few frames later) added to `out`.
    ///
    /// (stage 18) An AV1 temporal unit's dynamic HDR metadata (HDR10+'s, or a Dolby Vision RPU's level 1, in ITU-T
    /// T.35 metadata OBUs) is the frame it shows': the AV1 decoder gives a unit's metadata to the next frame it
    /// decodes, which is a hidden one (an alternate reference, shown later) where the unit has one before the frame
    /// it shows.
    pub fn decode(&mut self, data: &[u8], pts_us: i64, out: &mut Vec<DecodedFrame>) -> Result<(), String> {
        if self.codec == VideoCodec::Av1
            && let Some(d) = kompoz_video::dynamic::dynamic_in_sample(data, kompoz_video::dynamic::SampleCodec::Av1, 0)
        {
            self.side.retain(|(pts, _, _)| *pts != pts_us);
            if self.side.len() >= 64 {
                self.side.pop_front();
            }
            self.side.push_back((pts_us, d, true));
        }
        let from = out.len();
        let result = self.decode_frames(data, pts_us, out);
        self.attach_side(&mut out[from..]);
        result
    }

    fn decode_frames(&mut self, data: &[u8], pts_us: i64, out: &mut Vec<DecodedFrame>) -> Result<(), String> {
        let from = out.len();
        let result = self.inner.decode(data, pts_us, out);
        self.decoded += (out.len() - from) as u64;
        result
    }

    /// The frames still inside the decoder, at the stream's end.
    // (the signature is the same whatever codecs are built: only AV1 and VP9 hold frames back to push here, so
    // without them `out` is only sliced and clippy would ask for a slice)
    #[cfg_attr(not(any(feature = "av1", feature = "vpx")), allow(clippy::ptr_arg))]
    pub fn drain(&mut self, out: &mut Vec<DecodedFrame>) {
        let from = out.len();
        self.inner.drain(out);
        self.decoded += (out.len() - from) as u64;
        self.attach_side(&mut out[from..]);
    }

    /// Forgets the stream so far (a seek): the next coded frame given must be a key frame.
    pub fn reset(&mut self) {
        self.decoded = 0;
        self.side.clear();
        self.inner.reset();
    }

    /// How many frames it has given since it was made or reset.
    pub fn decoded(&self) -> u64 {
        self.decoded
    }
}

/// The dynamic HDR metadata a T.35 message (from its country code on) holds: HDR10+'s, or a Dolby Vision RPU's
/// level 1 (AV1's form: Dolby's provider code, an EMDF container).
/// (stage 18) The dynamic HDR metadata an ITU-T T.35 message carries (HDR10+, a Dolby Vision RPU): what Matroska's
/// BlockAdditional of ID 4 holds beside a frame (Media3's `DecoderInputBuffer.supplementalData` for VP9).
pub fn dynamic_of_t35(t35: &[u8]) -> Option<DynamicHdr> {
    kompoz_video::Hdr10Plus::parse_t35(t35)
        .map(|h| h.dynamic())
        .or_else(|| kompoz_video::dynamic::dolby_vision_t35(t35))
}
