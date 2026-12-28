//! (stage 20) KompozR's VP8 and VP9 decoders (kompoz-vpx) as a codec library of the media engine: linked into a
//! program (the umbrella's `media-codecs-vpx`, or this crate added and anchored with
//! [`link_codecs!`](kompoz_media_codec::link_codecs)), its players decode VP8 and VP9 themselves where the platform
//! doesn't (or the app prefers KompozR's: `ExtensionRendererMode`). Its frames are the decoder's pooled planes, not
//! copied. (A stream's layout and colours are read from its key frame by the engine itself: no decoder needed.)

use kompoz_media_codec::{CodecLibrary, DecodedFrame, StreamHints, VideoCodec, VideoDecoder};
use kompoz_video::PlaneLayout;
use kompoz_video::software::PlanarFrame;

kompoz_media_codec::codec_library!(CodecLibrary {
    name: "vpx",
    video: &[VideoCodec::Vp8, VideoCodec::Vp9],
    video_decoder: decoder,
    ..CodecLibrary::NONE
});

/// Registers this library explicitly ([`kompoz_media_codec::add`]): where the program has no linked section.
pub fn register() {
    kompoz_media_codec::add(&KOMPOZ_CODECS);
}

enum Inner {
    Vp8(Box<kompoz_vpx::Vp8Decoder>),
    Vp9(Box<kompoz_vpx::Vp9Decoder>),
}

struct Vpx {
    inner: Inner,
    hints: StreamHints,
}

fn decoder(codec: VideoCodec, _: &[u8], hints: &StreamHints, threads: usize) -> Result<Box<dyn VideoDecoder>, String> {
    let inner = match codec {
        VideoCodec::Vp8 => Inner::Vp8(Box::new(kompoz_vpx::Vp8Decoder::new())),
        // (frame-parallel from two threads, the faster way: frames come out a packet or two later, each with its
        // packet's time)
        VideoCodec::Vp9 => Inner::Vp9(Box::new(kompoz_vpx::Vp9Decoder::with_threads_auto(
            kompoz_media_codec::decoder_threads(threads),
        ))),
        _ => return Err(format!("{} isn't VP8 or VP9", codec.mime())),
    };
    Ok(Box::new(Vpx { inner, hints: *hints }))
}

impl Vpx {
    fn push(&self, frame: kompoz_vpx::Frame, pts_us: i64, out: &mut Vec<DecodedFrame>) {
        if let Some(frame) = planar(frame).into_video_frame(&self.hints) {
            out.push(DecodedFrame { pts_us, frame });
        }
    }
}

impl VideoDecoder for Vpx {
    fn decode(&mut self, data: &[u8], pts_us: i64, out: &mut Vec<DecodedFrame>) -> Result<(), String> {
        let frame = match &mut self.inner {
            Inner::Vp8(d) => d.decode(data).map_err(|e| format!("VP8: {e:?}"))?.map(|f| (f, pts_us)),
            Inner::Vp9(d) => d.decode_tagged(data, pts_us).map_err(|e| format!("VP9: {e:?}"))?,
        };
        if let Some((frame, pts_us)) = frame {
            self.push(frame, pts_us, out);
        }
        Ok(())
    }

    fn drain(&mut self, out: &mut Vec<DecodedFrame>) {
        // (VP8 holds none back: one frame in, its picture out)
        if let Inner::Vp9(d) = &mut self.inner {
            let frames: Vec<_> = std::iter::from_fn(|| d.flush_tagged()).collect();
            for (frame, pts_us) in frames {
                self.push(frame, pts_us, out);
            }
        }
    }

    fn reset(&mut self) {
        match &mut self.inner {
            Inner::Vp8(d) => d.reset(),
            Inner::Vp9(d) => d.reset(),
        }
    }
}

/// kompoz-vpx's frame described for the renderer (kompoz-video's [`PlanarFrame`]): its planes the decoder's pooled
/// buffer, shared. VP8 and VP9 say no pixel aspect ratio (the decoder's (1, 1)) and no chroma siting (the decoder's
/// is the usual assumption): the container's, else H.273's default.
pub fn planar(frame: kompoz_vpx::Frame) -> PlanarFrame {
    let planes = frame.planes.map(|p| PlaneLayout { offset: p.offset, stride: p.stride }).into_iter().take(3).collect();
    let v = frame.visible;
    PlanarFrame {
        planes,
        width: frame.width,
        height: frame.height,
        visible: (v.x, v.y, v.width, v.height),
        bit_depth: frame.bit_depth,
        subsampling: (frame.subsampling.x, frame.subsampling.y),
        monochrome: false,
        h273: frame.color.h273,
        full_range: frame.color.full_range,
        chroma_siting: None,
        hdr: None,
        dynamic_hdr: None,
        pixel_aspect: None,
        data: Box::new(frame.data),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The library is the program's once linked: VP8 and VP9 decoded, nothing else; a frame that isn't VP9 refused.
    #[test]
    fn the_linked_library_decodes_vp8_and_vp9() {
        assert!(VideoCodec::Vp8.decodes() && VideoCodec::Vp9.decodes() && !VideoCodec::Av1.decodes());
        let mut d = kompoz_media_codec::video_decoder(VideoCodec::Vp9, &[], &StreamHints::default(), 1).expect("VP9");
        let mut out = Vec::new();
        assert!(d.decode(&[0, 1, 2], 0, &mut out).is_err() && out.is_empty());
        d.reset();
        d.drain(&mut out);
        assert!(out.is_empty());
    }
}
