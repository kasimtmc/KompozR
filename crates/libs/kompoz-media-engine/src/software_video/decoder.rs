//! One decoder over KompozR's three: coded frames in (each with its presentation time), the frames to show out as
//! the renderer takes them, the decoders' pooled planes not copied.

// (a build without any decoder: no codec makes one)
#![cfg_attr(not(any(feature = "av1", feature = "vpx", feature = "theora")), allow(unreachable_code))]

use super::{StreamHints, VideoCodec};
#[cfg(any(feature = "av1", feature = "vpx", feature = "theora"))]
use kompoz_video::software::SoftwareFrame;
use kompoz_video::{DynamicHdr, GpuVideoFrame};

/// A decoded frame, ready for a [`VideoOutput`](crate::VideoOutput).
#[derive(Debug)]
pub struct DecodedFrame {
    /// When it is shown, in microseconds of the media's time (the coded frame's).
    pub pts_us: i64,
    pub frame: GpuVideoFrame,
}

enum Inner {
    #[cfg(feature = "av1")]
    Av1(Box<kompoz_av1::Av1Decoder>),
    #[cfg(feature = "vpx")]
    Vp8(Box<kompoz_vpx::Vp8Decoder>),
    #[cfg(feature = "vpx")]
    Vp9(Box<kompoz_vpx::Vp9Decoder>),
    #[cfg(feature = "theora")]
    Theora(Box<kompoz_theora::TheoraDecoder>),
}

/// KompozR's decoder of a video stream: `kompoz-av1`'s, `kompoz-vpx`'s or `kompoz-theora`'s.
pub struct SoftwareVideoDecoder {
    codec: VideoCodec,
    #[allow(dead_code)]
    inner: Inner,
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

/// How many threads a decoder of `threads` (0: chosen from the machine) runs.
#[cfg(any(feature = "av1", feature = "vpx"))]
fn thread_count(threads: usize) -> usize {
    if threads > 0 {
        return threads;
    }
    // (the fast cores: on a phone with 6 fast cores of 8, AV1 1080p decoded at 290-296 frames a second on 6 threads
    // against 279-281 on 8, SVT-AV1's at 228-236 against 151-153, and VP9 frame-parallel as fast on 6 as on 8; the
    // web counts its worker pool's threads)
    #[cfg(not(target_family = "wasm"))]
    return kompoz_cpus::fast_cores().clamp(1, 8);
    #[cfg(target_family = "wasm")]
    kompoz_thread::available_parallelism().map_or(1, |n| n.get()).clamp(1, 8)
}

impl SoftwareVideoDecoder {
    /// A decoder of `codec`: `config` is what the container keeps for it (Matroska's `CodecPrivate`, MP4's
    /// `av1C`: AV1's configuration OBUs; Theora's three headers, Xiph-laced; nothing for VP8 and VP9); `hints`
    /// what the container says of the picture; `threads` how many it decodes on (0: chosen from the machine; AV1 and
    /// VP9 use threads, on the web one).
    pub fn new(codec: VideoCodec, config: &[u8], hints: StreamHints, threads: usize) -> Result<Self, String> {
        let _ = (config, threads, &hints);
        let inner = match codec {
            #[cfg(feature = "av1")]
            VideoCodec::Av1 => {
                let settings = kompoz_av1::Av1DecoderSettings {
                    threads: thread_count(threads) as u32,
                    ..kompoz_av1::Av1DecoderSettings::default()
                };
                let mut decoder = kompoz_av1::Av1Decoder::new(settings).map_err(|e| e.to_string())?;
                // (`av1C`: a marker and version byte, three of the sequence's description, then its configuration
                // OBUs: the sequence header, which the first key frame repeats)
                if config.len() > 4 && config[0] & 0x80 != 0 {
                    let _ = decoder.send_data(&config[4..], -1);
                    while let Ok(Some(_)) = decoder.get_picture() {}
                }
                Inner::Av1(Box::new(decoder))
            }
            #[cfg(feature = "vpx")]
            VideoCodec::Vp8 => Inner::Vp8(Box::new(kompoz_vpx::Vp8Decoder::new())),
            #[cfg(feature = "vpx")]
            // (frame-parallel from two threads, the faster way: frames come out a packet or two later, each with
            // its packet's time)
            VideoCodec::Vp9 => Inner::Vp9(Box::new(kompoz_vpx::Vp9Decoder::with_threads_auto(thread_count(threads)))),
            #[cfg(feature = "theora")]
            VideoCodec::Theora => {
                let headers = super::xiph_unlace(config).filter(|h| h.len() == 3).ok_or("no Theora headers")?;
                let decoder = kompoz_theora::TheoraDecoder::new(headers).map_err(|e| format!("Theora: {e:?}"))?;
                Inner::Theora(Box::new(decoder))
            }
            #[allow(unreachable_patterns)]
            _ => return Err(format!("{} isn't decoded by this build of KompozR", codec.mime())),
        };
        // (stage 18) a Dolby Vision stream whose base layer no other decoder shows right (profile 10.0's IPT)
        if let Some(kompoz_video::DolbyVisionPlayback::Unsupported(why)) =
            hints.dolby_vision.map(|dv| dv.playback(false))
        {
            return Err(why.into());
        }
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
        let _ = (data, pts_us, &out);
        match &mut self.inner {
            #[cfg(feature = "av1")]
            Inner::Av1(d) => {
                d.send_data(data, pts_us).map_err(|e| e.to_string())?;
                self.take_av1(out)
            }
            #[cfg(feature = "vpx")]
            Inner::Vp8(d) => {
                let frame = d.decode(data).map_err(|e| format!("VP8: {e:?}"))?;
                self.push(frame, pts_us, out);
                Ok(())
            }
            #[cfg(feature = "vpx")]
            Inner::Vp9(d) => {
                let frame = d.decode_tagged(data, pts_us).map_err(|e| format!("VP9: {e:?}"))?;
                if let Some((frame, pts_us)) = frame {
                    self.push(Some(frame), pts_us, out);
                }
                Ok(())
            }
            #[cfg(feature = "theora")]
            Inner::Theora(d) => {
                let frame = d.decode(data).map_err(|e| format!("Theora: {e:?}"))?;
                self.push(Some(frame), pts_us, out);
                Ok(())
            }
            #[allow(unreachable_patterns)]
            _ => Ok(()),
        }
    }

    #[cfg(any(feature = "vpx", feature = "theora"))]
    fn push<F: SoftwareFrame>(&mut self, frame: Option<F>, pts_us: i64, out: &mut Vec<DecodedFrame>) {
        if let Some(frame) = frame.and_then(|f| f.into_video_frame(&self.hints)) {
            self.decoded += 1;
            out.push(DecodedFrame { pts_us, frame });
        }
    }

    #[cfg(feature = "av1")]
    fn take_av1(&mut self, out: &mut Vec<DecodedFrame>) -> Result<(), String> {
        // (with AV1 the only codec enabled, `Inner` has no other variant: the pattern always matches)
        #[allow(irrefutable_let_patterns)]
        let Inner::Av1(d) = &mut self.inner else { return Ok(()) };
        loop {
            match d.get_picture() {
                Ok(Some(frame)) => {
                    let pts_us = frame.pts;
                    if let Some(frame) = frame.into_video_frame(&self.hints) {
                        self.decoded += 1;
                        out.push(DecodedFrame { pts_us, frame });
                    }
                }
                Ok(None) => return Ok(()),
                Err(e) => return Err(e.to_string()),
            }
        }
    }

    /// The frames still inside the decoder, at the stream's end.
    // (the signature is the same whatever codecs are built: only AV1 and VP9 hold frames back to push here, so
    // without them `out` is only sliced and clippy would ask for a slice)
    #[cfg_attr(not(any(feature = "av1", feature = "vpx")), allow(clippy::ptr_arg))]
    pub fn drain(&mut self, out: &mut Vec<DecodedFrame>) {
        let from = out.len();
        match &mut self.inner {
            #[cfg(feature = "av1")]
            Inner::Av1(d) => {
                d.drain();
                let _ = self.take_av1(out);
            }
            #[cfg(feature = "vpx")]
            Inner::Vp9(d) => {
                let frames: Vec<_> = std::iter::from_fn(|| d.flush_tagged()).collect();
                for (frame, pts_us) in frames {
                    self.push(Some(frame), pts_us, out);
                }
            }
            // (VP8 and Theora hold none back: one frame in, its picture out)
            #[allow(unreachable_patterns)]
            _ => {}
        }
        self.attach_side(&mut out[from..]);
    }

    /// Forgets the stream so far (a seek): the next coded frame given must be a key frame.
    pub fn reset(&mut self) {
        self.decoded = 0;
        self.side.clear();
        match &mut self.inner {
            #[cfg(feature = "av1")]
            Inner::Av1(d) => d.flush(),
            #[cfg(feature = "vpx")]
            Inner::Vp8(d) => d.reset(),
            #[cfg(feature = "vpx")]
            Inner::Vp9(d) => d.reset(),
            #[cfg(feature = "theora")]
            Inner::Theora(d) => d.reset(),
            #[allow(unreachable_patterns)]
            _ => {}
        }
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
