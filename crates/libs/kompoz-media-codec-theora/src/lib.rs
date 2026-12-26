//! (stage 20) KompozR's Theora decoder (kompoz-theora) as a codec library of the media engine: linked into a program
//! (the umbrella's `media-codecs-theora`, or this crate added and anchored with
//! [`link_codecs!`](kompoz_media_codec::link_codecs)), its players decode Theora themselves where the platform
//! doesn't (or the app prefers KompozR's: `ExtensionRendererMode`). Its frames are the decoder's pooled planes, not
//! copied. (Ogg's Theora pages and a stream's layout are read by the engine itself: no decoder needed.)

use kompoz_media_codec::{CodecLibrary, DecodedFrame, StreamHints, VideoCodec, VideoDecoder, xiph_unlace};
use kompoz_video::software::PlanarFrame;
use kompoz_video::{ChromaSiting, PlaneLayout};

kompoz_media_codec::codec_library!(CodecLibrary {
    name: "theora",
    video: &[VideoCodec::Theora],
    video_decoder: decoder,
    ..CodecLibrary::NONE
});

/// Registers this library explicitly ([`kompoz_media_codec::add`]): where the program has no linked section.
pub fn register() {
    kompoz_media_codec::add(&KOMPOZ_CODECS);
}

struct Theora {
    decoder: kompoz_theora::TheoraDecoder,
    hints: StreamHints,
}

/// A decoder of a stream whose three headers are `config`, Xiph-laced.
fn decoder(_: VideoCodec, config: &[u8], hints: &StreamHints, _: usize) -> Result<Box<dyn VideoDecoder>, String> {
    let headers = xiph_unlace(config).filter(|h| h.len() == 3).ok_or("no Theora headers")?;
    let decoder = kompoz_theora::TheoraDecoder::new(headers).map_err(|e| format!("Theora: {e:?}"))?;
    Ok(Box::new(Theora { decoder, hints: *hints }))
}

impl VideoDecoder for Theora {
    // (one frame in, its picture out: none held back)
    fn decode(&mut self, data: &[u8], pts_us: i64, out: &mut Vec<DecodedFrame>) -> Result<(), String> {
        let frame = self.decoder.decode(data).map_err(|e| format!("Theora: {e:?}"))?;
        if let Some(frame) = planar(frame).into_video_frame(&self.hints) {
            out.push(DecodedFrame { pts_us, frame });
        }
        Ok(())
    }

    fn reset(&mut self) {
        self.decoder.reset();
    }
}

/// kompoz-theora's frame described for the renderer (kompoz-video's [`PlanarFrame`]): its planes the decoder's pooled
/// buffer, shared; the picture region shown; chroma centred, as Theora's specification says; the pixel aspect ratio
/// its header says.
pub fn planar(frame: kompoz_theora::Frame) -> PlanarFrame {
    let planes = frame.planes.map(|p| PlaneLayout { offset: p.offset, stride: p.stride }).into_iter().take(3).collect();
    let v = frame.visible;
    let s = frame.color.chroma_siting;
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
        chroma_siting: Some(ChromaSiting { horizontal_center: s.horizontal_center, vertical_top: !s.vertical_center }),
        hdr: None,
        dynamic_hdr: None,
        pixel_aspect: Some(frame.pixel_aspect).filter(|&(n, d)| n > 0 && d > 0),
        data: Box::new(frame.data),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The library is the program's once linked: Theora decoded, nothing else; a stream without its headers refused.
    #[test]
    fn the_linked_library_decodes_theora() {
        assert!(VideoCodec::Theora.decodes() && !VideoCodec::Vp8.decodes());
        let missing = kompoz_media_codec::video_decoder(VideoCodec::Theora, &[], &StreamHints::default(), 1);
        assert_eq!(missing.err().as_deref(), Some("no Theora headers"));
    }
}
