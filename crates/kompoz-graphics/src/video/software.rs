//! (stage 18) Frames of KompozR's own software decoders as [`GpuVideoFrame`]s: kompoz-av1's (AV1), kompoz-vpx's (VP8,
//! VP9) and kompoz-theora's (Theora), each behind the feature of its name (`av1`, `vpx`, `theora`). A frame's planes
//! stay where the decoder wrote them: the frame keeps the decoder's pooled buffer (an `Arc`, shared) as its
//! [`VideoBuffer::Planes`] bytes, which go back to the decoder's pool when the last renderer is done with it. Nothing
//! is copied or converted on the CPU; the renderer uploads the planes and makes them RGB on the GPU.
//!
//! A player engine hands each decoded frame over with [`SoftwareFrame::into_video_frame`], and what its container
//! says that the bitstream doesn't ([`StreamHints`]: colours VP8 and VP9 leave unsaid, a pixel aspect ratio, HDR
//! metadata, an orientation). [`PlanarFrame`] is the part common to the three (and to any other planar decoder):
//! the frame described, made a [`GpuVideoFrame`] by [`PlanarFrame::into_video_frame`].
//!
//! What each decoder's frame becomes:
//! - the format by its bit depth and subsampling ([`VideoPixelFormat::planar`]): 4:2:0, 4:2:2, 4:4:0, 4:4:4 at 8, 10
//!   or 12 bits, AV1's monochrome as luma alone; RGB in planes (VP9's sRGB, AV1's identity matrix) a 4:4:4 format
//!   whose matrix is [`YCbCrMatrix::Identity`](super::YCbCrMatrix::Identity);
//! - the colours from the stream's H.273 code points ([`VideoColor::from_h273`]), what it leaves unspecified (2) from
//!   the container's, else guessed by the picture's height as players do; the range as the stream says; chroma
//!   sited as the stream says (AV1's chroma_sample_position, Theora's centred chroma), else as the container says,
//!   else H.273's default (left, between rows: MPEG-2's, what VP8 and VP9 are taken as);
//! - HDR10's static metadata (AV1's metadata OBUs, else the container's) and dynamic metadata for the tone mapper:
//!   HDR10+'s (AV1's ITU-T T.35 messages) or (stage 18) a Dolby Vision RPU's level 1 (AV1 profile 10's T.35
//!   messages); a Dolby Vision stream's base layer shown in the colours its configuration says it is compatible with;
//! - the part shown (Theora's picture region) and the size it is shown at: the pixel aspect ratio the container says,
//!   else the stream's (Theora's header; AV1's render size, as dav1d's players take it; VP9's render size is not
//!   applied, as libvpx's and FFmpeg's players don't), turned as the container says.

use super::{
    ChromaSiting, DynamicHdr, GpuVideoFrame, HdrMetadata, PlaneBytes, PlaneLayout, VideoBuffer, VideoColor,
    VideoPixelFormat,
};

/// What a stream's container (or its engine) says of the frames that their bitstream may not.
#[derive(Clone, Copy, PartialEq, Debug, Default)]
pub struct StreamHints {
    /// H.273's `(colour_primaries, transfer_characteristics, matrix_coefficients)` (Matroska's `Colour`, MP4's `colr`
    /// `nclx`): each used where the bitstream's is 2 (unspecified). VP8 and VP9 say the matrix at most.
    pub h273: Option<(u8, u8, u8)>,
    /// Where chroma sits (Matroska's `ChromaSitingHorz`/`Vert`, H.273's chroma_sample_loc_type): used where the
    /// bitstream doesn't say.
    pub chroma_siting: Option<ChromaSiting>,
    /// HDR10's static metadata (Matroska's `MasteringMetadata`, MP4's `mdcv`/`clli`): used where the bitstream has
    /// none.
    pub hdr: Option<HdrMetadata>,
    /// The pixel aspect ratio (width : height of a pixel): over the bitstream's.
    pub pixel_aspect: Option<(u32, u32)>,
    /// Quarter turns clockwise the picture is shown turned by, and whether it is mirrored (left to right, before
    /// turning): the container's orientation.
    pub quarter_turns: i32,
    pub mirrored: bool,
    /// (stage 18) The stream's Dolby Vision configuration (MP4's `dvcC`/`dvvC`/`dvwC`, Matroska's block addition
    /// mapping): KompozR's decoders decode its base layer, shown in the colours the base is compatible with
    /// ([`DolbyVisionConfig::playback`](super::DolbyVisionConfig::playback) without a Dolby Vision decoder) over
    /// what the bitstream says; its RPUs' level 1 is each frame's dynamic metadata.
    pub dolby_vision: Option<super::DolbyVisionConfig>,
}

/// (stage 18) What a stream's bitstream says of its colours (a frame's, or its headers' read without decoding).
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct BitstreamColor {
    /// H.273's `(colour_primaries, transfer_characteristics, matrix_coefficients)`, 2 where it doesn't say.
    pub h273: (u8, u8, u8),
    pub full_range: bool,
    /// Where chroma sits, if it says.
    pub chroma_siting: Option<ChromaSiting>,
    /// HDR10's static metadata, if it has some.
    pub hdr: Option<HdrMetadata>,
}

impl BitstreamColor {
    /// The colours frames of it `height` high are shown in, as KompozR's decoders show them: its code points, what
    /// it leaves unspecified from `hints`' (the container's), else guessed by the height; its chroma siting, else the
    /// container's, else H.273's default (left); a Dolby Vision base layer's colours over them.
    pub fn color(&self, hints: &StreamHints, height: i32) -> VideoColor {
        let (p, t, m) = self.h273;
        let (hp, ht, hm) = hints.h273.unwrap_or((2, 2, 2));
        let pick = |own: u8, hint: u8| if own == 2 { hint } else { own };
        let mut color = VideoColor::from_h273(pick(p, hp), pick(t, ht), pick(m, hm), self.full_range, height);
        color.chroma_siting = self.chroma_siting.or(hints.chroma_siting).unwrap_or(ChromaSiting::LEFT);
        color.hdr = self.hdr.or(hints.hdr);
        if let Some(super::DolbyVisionPlayback::BaseLayer { transfer, primaries, matrix, .. }) =
            hints.dolby_vision.map(|dv| dv.playback(false))
        {
            super::container::apply_colors(&mut color, Some((transfer, primaries, matrix)), None);
        }
        color
    }
}

/// A planar frame of a software decoder, described: its planes' bytes (`data`, laid out as `planes` say) and what
/// they are. What the decoders' frames are turned into ([`SoftwareFrame`]) before they are a [`GpuVideoFrame`].
pub struct PlanarFrame {
    /// The planes' bytes, shared with the decoder (its pooled buffer: given back as the frame is dropped).
    pub data: PlaneBytes,
    /// Luma's, then Cb's and Cr's (luma's alone when `monochrome`): offset and stride in bytes.
    pub planes: Vec<PlaneLayout>,
    /// The coded size in luma samples (plane 0's).
    pub width: u32,
    pub height: u32,
    /// The part shown: x, y, width, height in luma samples.
    pub visible: (u32, u32, u32, u32),
    /// 8, 10 or 12 (above 8: two bytes a sample, little-endian, the value in the low bits).
    pub bit_depth: u8,
    /// Chroma's subsampling, log2 across and down ((1, 1) 4:2:0, (1, 0) 4:2:2, (0, 1) 4:4:0, (0, 0) 4:4:4).
    pub subsampling: (u8, u8),
    /// Luma alone (no chroma planes).
    pub monochrome: bool,
    /// H.273's `(colour_primaries, transfer_characteristics, matrix_coefficients)`, 2 where the bitstream doesn't say.
    pub h273: (u8, u8, u8),
    pub full_range: bool,
    /// Where chroma sits, if the bitstream says.
    pub chroma_siting: Option<ChromaSiting>,
    /// HDR10's static metadata, if the bitstream has it.
    pub hdr: Option<HdrMetadata>,
    /// HDR10+'s dynamic metadata of the frame, if it has some.
    pub dynamic_hdr: Option<DynamicHdr>,
    /// The pixel aspect ratio the bitstream says, if it says one.
    pub pixel_aspect: Option<(u32, u32)>,
}

impl PlanarFrame {
    /// The format its planes are in; none for a layout there is no format for (or plane count that doesn't fit it).
    pub fn format(&self) -> Option<VideoPixelFormat> {
        let shift = (self.subsampling.0 as u32, self.subsampling.1 as u32);
        let format = VideoPixelFormat::planar(self.bit_depth as u32, shift, self.monochrome)?;
        (self.planes.len() == format.planes()).then_some(format)
    }

    /// The colours its frame is shown in: the bitstream's code points, what it leaves unspecified from `hints`'.
    pub fn color(&self, hints: &StreamHints) -> VideoColor {
        let bitstream = BitstreamColor {
            h273: self.h273,
            full_range: self.full_range,
            chroma_siting: self.chroma_siting,
            hdr: self.hdr,
        };
        bitstream.color(hints, self.visible.3 as i32)
    }

    /// The frame for the renderer: none where its layout has no format or its planes don't fit their bytes.
    pub fn into_video_frame(self, hints: &StreamHints) -> Option<GpuVideoFrame> {
        let format = self.format()?;
        let color = self.color(hints);
        let (w, h) = (i32::try_from(self.width).ok()?, i32::try_from(self.height).ok()?);
        let (vx, vy, vw, vh) = self.visible;
        let visible = (vx as i32, vy as i32, vw as i32, vh as i32);
        if vw == 0 || vh == 0 || vx + vw > self.width || vy + vh > self.height {
            return None;
        }
        let (num, den) = hints.pixel_aspect.or(self.pixel_aspect).filter(|&(n, d)| n > 0 && d > 0).unwrap_or((1, 1));
        let shown_w = ((vw as u64 * num as u64 + den as u64 / 2) / den as u64).clamp(1, i32::MAX as u64) as i32;
        let dynamic_hdr = self.dynamic_hdr;
        let buffer = VideoBuffer::Planes { data: self.data, planes: self.planes };
        let mut frame = GpuVideoFrame::new(w, h, format, color, buffer, None);
        frame.visible = visible;
        frame.quarter_turns = hints.quarter_turns & 3;
        frame.mirrored = hints.mirrored;
        frame.display_size = if frame.quarter_turns & 1 == 1 { (vh as i32, shown_w) } else { (shown_w, vh as i32) };
        frame.dynamic_hdr = dynamic_hdr;
        frame.planes_fit().then_some(frame)
    }
}

/// A software decoder's frame, made a [`GpuVideoFrame`] without copying its planes: kompoz-av1's, kompoz-vpx's and
/// kompoz-theora's `Frame` (each with the feature of its crate's name).
pub trait SoftwareFrame {
    /// The frame described: its planes (the decoder's buffer, shared) and what they are.
    fn into_planar(self) -> PlanarFrame;

    /// The frame for the renderer, with what the container says (`hints`); none where its layout has no format.
    fn into_video_frame(self, hints: &StreamHints) -> Option<GpuVideoFrame>
    where
        Self: Sized,
    {
        self.into_planar().into_video_frame(hints)
    }
}

/// The smallest ratio `a : b` is.
#[cfg(any(feature = "av1", test))]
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

/// Planes' layouts as [`VideoBuffer::Planes`] takes them, the first `count`.
#[cfg(any(feature = "av1", feature = "vpx", feature = "theora"))]
fn layouts(planes: impl IntoIterator<Item = (usize, usize)>, count: usize) -> Vec<PlaneLayout> {
    planes.into_iter().take(count).map(|(offset, stride)| PlaneLayout { offset, stride }).collect()
}

#[cfg(feature = "av1")]
impl SoftwareFrame for kompoz_av1::Frame {
    fn into_planar(self) -> PlanarFrame {
        let count = self.plane_count();
        let planes = layouts(self.planes.map(|p| (p.offset, p.stride)), count);
        // (AV1's render size as the picture's aspect ratio, as dav1d's players — FFmpeg's, VLC's — take it)
        let (rw, rh) = self.render_size;
        let pixel_aspect = (rw > 0 && rh > 0 && (rw, rh) != (self.width, self.height))
            .then(|| reduced(rw as u64 * self.height as u64, rh as u64 * self.width as u64));
        let hdr = match (self.mastering_display, self.content_light) {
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
        // (HDR10+'s, else (stage 18) a Dolby Vision RPU's level 1: profile 10's T.35 messages)
        let message = |t: &kompoz_av1::ItuTT35| [&[t.country_code][..], &t.payload].concat();
        let dynamic_hdr = self
            .itu_t35
            .iter()
            .find(|t| t.is_hdr10_plus())
            .and_then(|t| super::Hdr10Plus::parse_t35(&message(t)).map(|h| h.dynamic()))
            .or_else(|| self.itu_t35.iter().find_map(|t| super::dynamic::dolby_vision_t35(&message(t))));
        let v = self.visible;
        PlanarFrame {
            planes,
            width: self.width,
            height: self.height,
            visible: (v.x, v.y, v.width, v.height),
            bit_depth: self.bit_depth,
            subsampling: (self.subsampling.x, self.subsampling.y),
            monochrome: self.monochrome,
            h273: self.color.h273,
            full_range: self.color.full_range,
            chroma_siting: self
                .color
                .chroma_siting
                .map(|s| ChromaSiting { horizontal_center: s.horizontal_center, vertical_top: !s.vertical_center }),
            hdr,
            dynamic_hdr,
            pixel_aspect,
            data: Box::new(self.data),
        }
    }
}

#[cfg(feature = "vpx")]
impl SoftwareFrame for kompoz_vpx::Frame {
    fn into_planar(self) -> PlanarFrame {
        let planes = layouts(self.planes.map(|p| (p.offset, p.stride)), 3);
        let v = self.visible;
        // (VP8 and VP9 say no pixel aspect ratio (the decoder's (1, 1)) and no chroma siting (the decoder's is the
        // usual assumption): the container's, else H.273's default.)
        PlanarFrame {
            planes,
            width: self.width,
            height: self.height,
            visible: (v.x, v.y, v.width, v.height),
            bit_depth: self.bit_depth,
            subsampling: (self.subsampling.x, self.subsampling.y),
            monochrome: false,
            h273: self.color.h273,
            full_range: self.color.full_range,
            chroma_siting: None,
            hdr: None,
            dynamic_hdr: None,
            pixel_aspect: None,
            data: Box::new(self.data),
        }
    }
}

#[cfg(feature = "theora")]
impl SoftwareFrame for kompoz_theora::Frame {
    fn into_planar(self) -> PlanarFrame {
        let planes = layouts(self.planes.map(|p| (p.offset, p.stride)), 3);
        let v = self.visible;
        let s = self.color.chroma_siting;
        PlanarFrame {
            planes,
            width: self.width,
            height: self.height,
            visible: (v.x, v.y, v.width, v.height),
            bit_depth: self.bit_depth,
            subsampling: (self.subsampling.x, self.subsampling.y),
            monochrome: false,
            h273: self.color.h273,
            full_range: self.color.full_range,
            // (Theora's chroma is centred, as its specification says)
            chroma_siting: Some(ChromaSiting {
                horizontal_center: s.horizontal_center,
                vertical_top: !s.vertical_center,
            }),
            hdr: None,
            dynamic_hdr: None,
            pixel_aspect: Some(self.pixel_aspect).filter(|&(n, d)| n > 0 && d > 0),
            data: Box::new(self.data),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::video::{ColorPrimaries, ColorRange, ColorTransfer, YCbCrMatrix};
    use std::sync::Arc;
    use std::sync::atomic::{AtomicUsize, Ordering};

    /// A decoder's shared buffer: counts how many hold it.
    struct Pooled(Arc<Vec<u8>>);

    impl AsRef<[u8]> for Pooled {
        fn as_ref(&self) -> &[u8] {
            &self.0
        }
    }

    /// A `w` × `h` planar frame of `bits` and `shift` (padded rows), in `buffer`.
    fn planar(buffer: &Arc<Vec<u8>>, w: u32, h: u32, bits: u8, shift: (u8, u8), mono: bool) -> PlanarFrame {
        let bytes = if bits > 8 { 2 } else { 1 };
        let (cw, ch) = ((w + (1 << shift.0) - 1) >> shift.0, (h + (1 << shift.1) - 1) >> shift.1);
        let (ys, cs) = ((w as usize * bytes).div_ceil(16) * 16, (cw as usize * bytes).div_ceil(16) * 16);
        let c0 = ys * h as usize;
        let mut planes = vec![PlaneLayout { offset: 0, stride: ys }];
        if !mono {
            planes.push(PlaneLayout { offset: c0, stride: cs });
            planes.push(PlaneLayout { offset: c0 + cs * ch as usize, stride: cs });
        }
        PlanarFrame {
            data: Box::new(Pooled(buffer.clone())),
            planes,
            width: w,
            height: h,
            visible: (0, 0, w, h),
            bit_depth: bits,
            subsampling: shift,
            monochrome: mono,
            h273: (2, 2, 2),
            full_range: false,
            chroma_siting: None,
            hdr: None,
            dynamic_hdr: None,
            pixel_aspect: None,
        }
    }

    #[test]
    fn every_layout_has_its_format_and_fits_its_planes() {
        use VideoPixelFormat as P;
        let buffer = Arc::new(vec![0u8; 1 << 16]);
        let cases = [
            (8, (1, 1), false, P::I420),
            (10, (1, 1), false, P::I010),
            (12, (1, 1), false, P::I012),
            (8, (1, 0), false, P::I422),
            (10, (1, 0), false, P::I210),
            (12, (1, 0), false, P::I212),
            (8, (0, 0), false, P::I444),
            (10, (0, 0), false, P::I410),
            (12, (0, 0), false, P::I412),
            (8, (0, 1), false, P::I440),
            (10, (0, 1), false, P::I440_10),
            (12, (0, 1), false, P::I440_12),
            (8, (1, 1), true, P::Gray8),
            (10, (1, 1), true, P::Gray10),
            (12, (1, 1), true, P::Gray12),
        ];
        for (bits, shift, mono, want) in cases {
            // (odd sizes: chroma rounded up)
            let frame = planar(&buffer, 33, 25, bits, shift, mono).into_video_frame(&StreamHints::default());
            let frame = frame.unwrap_or_else(|| panic!("{bits} bits {shift:?} mono {mono}: no frame"));
            assert_eq!(frame.format, want);
            assert_eq!(frame.format.code_scale().0, bits as u32);
            assert_eq!(frame.format.chroma_shift(), if mono { (0, 0) } else { (shift.0 as u32, shift.1 as u32) });
            assert_eq!(
                frame.format.plane_size(1, 33, 25),
                if mono {
                    (33, 25)
                } else {
                    ((33 + (1 << shift.0) - 1) >> shift.0, (25 + (1 << shift.1) - 1) >> shift.1)
                }
            );
            assert!(frame.planes_fit());
        }
        // No format: 9 bits, 4:1:1.
        assert!(planar(&buffer, 8, 8, 9, (1, 1), false).into_video_frame(&StreamHints::default()).is_none());
        assert!(planar(&buffer, 8, 8, 8, (2, 0), false).into_video_frame(&StreamHints::default()).is_none());
        // Planes past the buffer's end: none.
        let small = Arc::new(vec![0u8; 100]);
        assert!(planar(&small, 32, 32, 8, (1, 1), false).into_video_frame(&StreamHints::default()).is_none());
    }

    #[test]
    fn the_planes_are_the_decoders_buffer_kept_until_the_frame_goes() {
        let buffer = Arc::new(vec![7u8; 4096]);
        let frame = planar(&buffer, 16, 16, 8, (1, 1), false).into_video_frame(&StreamHints::default()).unwrap();
        assert_eq!(Arc::strong_count(&buffer), 2, "the frame holds the decoder's buffer");
        let VideoBuffer::Planes { data, .. } = &frame.buffer else { panic!("planes") };
        assert_eq!((**data).as_ref().as_ptr(), buffer.as_ptr(), "not copied");
        let shared = Arc::new(frame);
        let held = shared.clone();
        drop(shared);
        assert_eq!(Arc::strong_count(&buffer), 2, "a renderer still holds it");
        drop(held);
        assert_eq!(Arc::strong_count(&buffer), 1, "back to the decoder's pool");
    }

    #[test]
    fn colours_come_from_the_stream_then_the_container() {
        let buffer = Arc::new(vec![0u8; 1 << 16]);
        // PQ BT.2020 said by the stream, full range, top-left chroma.
        let mut f = planar(&buffer, 64, 32, 10, (1, 1), false);
        f.h273 = (9, 16, 9);
        f.full_range = true;
        f.chroma_siting = Some(ChromaSiting::TOP_LEFT);
        let c = f.color(&StreamHints { h273: Some((1, 1, 1)), ..StreamHints::default() });
        assert_eq!(
            (c.primaries, c.transfer, c.matrix, c.range, c.chroma_siting),
            (ColorPrimaries::Bt2020, ColorTransfer::Pq, YCbCrMatrix::Bt2020, ColorRange::Full, ChromaSiting::TOP_LEFT)
        );
        // VP9's: the matrix said (BT.709), primaries and transfer the container's (HLG BT.2020), siting its.
        let mut f = planar(&buffer, 64, 32, 10, (1, 1), false);
        f.h273 = (2, 2, 1);
        let hints =
            StreamHints { h273: Some((9, 18, 9)), chroma_siting: Some(ChromaSiting::CENTER), ..StreamHints::default() };
        let c = f.color(&hints);
        assert_eq!(
            (c.primaries, c.transfer, c.matrix, c.chroma_siting),
            (ColorPrimaries::Bt2020, ColorTransfer::Hlg, YCbCrMatrix::Bt709, ChromaSiting::CENTER)
        );
        // Nothing said: guessed from the height (SD: BT.601), chroma left; RGB planes: the identity.
        let f = planar(&buffer, 64, 32, 8, (1, 1), false);
        let c = f.color(&StreamHints::default());
        assert_eq!((c.matrix, c.range, c.chroma_siting), (YCbCrMatrix::Bt601, ColorRange::Limited, ChromaSiting::LEFT));
        let mut f = planar(&buffer, 64, 32, 8, (0, 0), false);
        (f.h273, f.full_range) = ((1, 13, 0), true);
        let frame = f.into_video_frame(&StreamHints::default()).unwrap();
        assert_eq!((frame.format, frame.color.matrix), (VideoPixelFormat::I444, YCbCrMatrix::Identity));
        // HDR10 metadata: the stream's over the container's.
        let own = HdrMetadata { max_content_light_level: 800.0, ..HdrMetadata::default() };
        let theirs = HdrMetadata { max_content_light_level: 400.0, ..HdrMetadata::default() };
        let mut f = planar(&buffer, 64, 32, 10, (1, 1), false);
        let hints = StreamHints { hdr: Some(theirs), ..StreamHints::default() };
        assert_eq!(f.color(&hints).hdr, Some(theirs));
        f.hdr = Some(own);
        assert_eq!(f.color(&hints).hdr, Some(own));
    }

    #[test]
    fn the_shown_part_its_aspect_and_turns() {
        let buffer = Arc::new(vec![0u8; 1 << 16]);
        // Theora's picture region with a 4:3 pixel, turned a quarter by the container.
        let mut f = planar(&buffer, 64, 48, 8, (1, 1), false);
        f.visible = (2, 4, 60, 40);
        f.pixel_aspect = Some((4, 3));
        let frame = f.into_video_frame(&StreamHints { quarter_turns: 1, ..StreamHints::default() }).unwrap();
        assert_eq!(frame.visible, (2, 4, 60, 40));
        assert_eq!(frame.display_size, (40, 80));
        assert_eq!(frame.quarter_turns, 1);
        // The container's aspect ratio over the stream's.
        let mut f = planar(&buffer, 64, 48, 8, (1, 1), false);
        f.pixel_aspect = Some((4, 3));
        let frame = f.into_video_frame(&StreamHints { pixel_aspect: Some((1, 2)), ..StreamHints::default() });
        assert_eq!(frame.unwrap().display_size, (32, 48));
        // A region past the frame: none.
        let mut f = planar(&buffer, 64, 48, 8, (1, 1), false);
        f.visible = (8, 0, 64, 48);
        assert!(f.into_video_frame(&StreamHints::default()).is_none());
        assert_eq!(reduced(1920 * 1080, 1080 * 1440), (4, 3));
    }

    #[test]
    fn a_dropped_frame_gives_its_buffer_back_once() {
        static DROPS: AtomicUsize = AtomicUsize::new(0);
        struct Counted(Vec<u8>);
        impl AsRef<[u8]> for Counted {
            fn as_ref(&self) -> &[u8] {
                &self.0
            }
        }
        impl Drop for Counted {
            fn drop(&mut self) {
                DROPS.fetch_add(1, Ordering::SeqCst);
            }
        }
        let mut f = planar(&Arc::new(Vec::new()), 4, 4, 8, (1, 1), true);
        f.data = Box::new(Counted(vec![0; 64]));
        let frame = f.into_video_frame(&StreamHints::default()).unwrap();
        assert_eq!(frame.format, VideoPixelFormat::Gray8);
        drop(frame);
        assert_eq!(DROPS.load(Ordering::SeqCst), 1);
    }
}
