//! (stage 20) KompozR's AV1 decoder (kompoz-av1) as a codec library of the media engine: linked into a program
//! (the umbrella's `media-codecs-av1`, or this crate added and anchored with
//! [`link_codecs!`](kompoz_media_codec::link_codecs)), its players decode AV1 themselves where the platform doesn't
//! (or the app prefers KompozR's: `ExtensionRendererMode`). Its frames are the decoder's pooled planes, not copied.
//!
//! kompoz-av1 builds its assembly with nasm on x86 (the Arm assembly with the C compiler): what an app that adds AV1
//! needs to build, and nobody else.

use kompoz_media_codec::{
    BitstreamColor, CodecLibrary, DecodedFrame, StreamHints, StreamLayout, VideoCodec, VideoDecoder,
};
use kompoz_video::software::PlanarFrame;
use kompoz_video::{ChromaSiting, HdrMetadata, PlaneLayout};

kompoz_media_codec::codec_library!(CodecLibrary {
    name: "av1",
    video: &[VideoCodec::Av1],
    video_decoder: decoder,
    video_headers: headers,
    ..CodecLibrary::NONE
});

/// Registers this library explicitly ([`kompoz_media_codec::add`]): where the program has no linked section.
pub fn register() {
    kompoz_media_codec::add(&KOMPOZ_CODECS);
}

struct Av1 {
    decoder: kompoz_av1::Av1Decoder,
    hints: StreamHints,
}

fn decoder(_: VideoCodec, config: &[u8], hints: &StreamHints, threads: usize) -> Result<Box<dyn VideoDecoder>, String> {
    let settings = kompoz_av1::Av1DecoderSettings {
        threads: kompoz_media_codec::decoder_threads(threads) as u32,
        ..kompoz_av1::Av1DecoderSettings::default()
    };
    let mut decoder = kompoz_av1::Av1Decoder::new(settings).map_err(|e| e.to_string())?;
    // (`av1C`: a marker and version byte, three of the sequence's description, then its configuration OBUs: the
    // sequence header, which the first key frame repeats)
    if config.len() > 4 && config[0] & 0x80 != 0 {
        let _ = decoder.send_data(&config[4..], -1);
        while let Ok(Some(_)) = decoder.get_picture() {}
    }
    Ok(Box::new(Av1 { decoder, hints: *hints }))
}

impl Av1 {
    /// The pictures the decoder has ready, each with its temporal unit's time.
    fn take(&mut self, out: &mut Vec<DecodedFrame>) -> Result<(), String> {
        loop {
            match self.decoder.get_picture() {
                Ok(Some(frame)) => {
                    let pts_us = frame.pts;
                    if let Some(frame) = planar(frame).into_video_frame(&self.hints) {
                        out.push(DecodedFrame { pts_us, frame });
                    }
                }
                Ok(None) => return Ok(()),
                Err(e) => return Err(e.to_string()),
            }
        }
    }
}

impl VideoDecoder for Av1 {
    fn decode(&mut self, data: &[u8], pts_us: i64, out: &mut Vec<DecodedFrame>) -> Result<(), String> {
        self.decoder.send_data(data, pts_us).map_err(|e| e.to_string())?;
        self.take(out)
    }

    fn drain(&mut self, out: &mut Vec<DecodedFrame>) {
        self.decoder.drain();
        let _ = self.take(out);
    }

    fn reset(&mut self) {
        self.decoder.flush();
    }
}

/// A stream's layout and colours from its sequence header: the key frame's, else the `av1C` record's configOBUs
/// (after its 4 bytes).
fn headers(_: VideoCodec, config: &[u8], key_frame: &[u8]) -> Option<(StreamLayout, BitstreamColor)> {
    let info = kompoz_av1::parse_sequence_header(key_frame)
        .or_else(|_| kompoz_av1::parse_sequence_header(config.get(4..).unwrap_or_default()))
        .ok()?;
    let chroma_siting = info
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
        BitstreamColor { h273: info.color.h273, full_range: info.color.full_range, chroma_siting, hdr: None },
    ))
}

/// The smallest ratio `a : b` is.
fn reduced(a: u64, b: u64) -> (u32, u32) {
    fn gcd(a: u64, b: u64) -> u64 {
        if b == 0 { a } else { gcd(b, a % b) }
    }
    let g = gcd(a, b).max(1);
    let (a, b) = (a / g, b / g);
    // (beyond u32: scaled down, the ratio near enough)
    let k = (a.max(b) / u32::MAX as u64) + 1;
    ((a / k).max(1) as u32, (b / k).max(1) as u32)
}

/// kompoz-av1's frame described for the renderer (kompoz-video's [`PlanarFrame`]): its planes the decoder's pooled
/// buffer, shared; AV1's render size as the picture's aspect ratio, as dav1d's players (FFmpeg's, VLC's) take it;
/// HDR10's static metadata and HDR10+'s (else, stage 18, a Dolby Vision RPU's level 1: profile 10's T.35 messages)
/// dynamic metadata.
pub fn planar(frame: kompoz_av1::Frame) -> PlanarFrame {
    let count = frame.plane_count();
    let planes =
        frame.planes.map(|p| PlaneLayout { offset: p.offset, stride: p.stride }).into_iter().take(count).collect();
    let (rw, rh) = frame.render_size;
    let pixel_aspect = (rw > 0 && rh > 0 && (rw, rh) != (frame.width, frame.height))
        .then(|| reduced(rw as u64 * frame.height as u64, rh as u64 * frame.width as u64));
    let hdr = match (frame.mastering_display, frame.content_light) {
        (None, None) => None,
        (m, c) => {
            let mut hdr = HdrMetadata::default();
            if let Some(m) = m {
                [hdr.red, hdr.green, hdr.blue] = m.primaries;
                hdr.white = m.white_point;
                hdr.max_mastering_luminance = m.max_luminance;
                hdr.min_mastering_luminance = m.min_luminance;
            }
            if let Some(c) = c {
                hdr.max_content_light_level = c.max_content_light_level as f32;
                hdr.max_frame_average_light_level = c.max_frame_average_light_level as f32;
            }
            Some(hdr)
        }
    };
    let message = |t: &kompoz_av1::ItuTT35| [&[t.country_code][..], &t.payload].concat();
    let dynamic_hdr = frame
        .itu_t35
        .iter()
        .find(|t| t.is_hdr10_plus())
        .and_then(|t| kompoz_video::Hdr10Plus::parse_t35(&message(t)).map(|h| h.dynamic()))
        .or_else(|| frame.itu_t35.iter().find_map(|t| kompoz_video::dynamic::dolby_vision_t35(&message(t))));
    let v = frame.visible;
    PlanarFrame {
        planes,
        width: frame.width,
        height: frame.height,
        visible: (v.x, v.y, v.width, v.height),
        bit_depth: frame.bit_depth,
        subsampling: (frame.subsampling.x, frame.subsampling.y),
        monochrome: frame.monochrome,
        h273: frame.color.h273,
        full_range: frame.color.full_range,
        chroma_siting: frame
            .color
            .chroma_siting
            .map(|s| ChromaSiting { horizontal_center: s.horizontal_center, vertical_top: !s.vertical_center }),
        hdr,
        dynamic_hdr,
        pixel_aspect,
        data: Box::new(frame.data),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ratios_are_reduced_and_kept_within_u32() {
        assert_eq!(reduced(1920 * 1080, 1440 * 1080), (4, 3));
        let (a, b) = reduced(u64::MAX / 3, 7);
        assert!(a > 0 && b > 0);
    }

    /// The library is the program's once linked: AV1 decoded, its headers read (none of a stream that isn't AV1).
    #[test]
    fn the_linked_library_decodes_av1() {
        assert!(VideoCodec::Av1.decodes() && !VideoCodec::Vp9.decodes());
        assert!(kompoz_media_codec::video_decoder(VideoCodec::Av1, &[], &StreamHints::default(), 1).is_ok());
        assert!(kompoz_media_codec::stream_headers(VideoCodec::Av1, &[], &[0, 1, 2]).is_none());
    }
}
