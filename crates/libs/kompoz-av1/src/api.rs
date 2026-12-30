// KompozR's own part of kompoz-av1 (not from rav1d), under the crate's license.
// SPDX-License-Identifier: BSD-2-Clause (see LICENSE)

//! KompozR's Rust API of the decoder: [`Av1Decoder`] takes AV1 data (OBUs: a temporal unit at a time, as IVF, MP4,
//! Matroska and WebM carry them) and gives [`Frame`]s: planar YCbCr in the decoder's own buffer (no copy), with
//! their colour description and HDR metadata.

use std::collections::VecDeque;
use std::fmt;
use std::ops::Deref;
use std::sync::Arc;

use crate::c_arc::CArc;
use crate::c_box::CRef;
use crate::error::Rav1dError;
use crate::in_range::InRange;
use crate::include::dav1d::common::Rav1dDataProps;
use crate::include::dav1d::data::Rav1dData;
use crate::include::dav1d::dav1d::{Rav1dDecodeFrameType, Rav1dSettings};
use crate::include::dav1d::headers::{Rav1dFrameType, Rav1dPixelLayout, Rav1dSequenceHeader};
use crate::include::dav1d::picture::Rav1dPicture;
use crate::internal::Rav1dContext;
use crate::log::Rav1dLogger;
use crate::obu::rav1d_parse_sequence_header;
use crate::{rav1d_close, rav1d_flush, rav1d_get_picture, rav1d_open, rav1d_send_data};

/// What went wrong.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
#[non_exhaustive]
pub enum Av1Error {
    /// The data isn't valid AV1 (or a setting is out of range).
    InvalidData,
    /// The stream uses something the decoder doesn't support.
    Unsupported,
    /// A frame is larger than [`Av1DecoderSettings::frame_size_limit`].
    FrameTooLarge,
    /// Not enough memory.
    OutOfMemory,
    /// The data had no sequence header (where one was needed).
    NoSequenceHeader,
    /// Any other failure of the decoder.
    Other,
}

impl fmt::Display for Av1Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Av1Error::InvalidData => "invalid AV1 data or setting",
            Av1Error::Unsupported => "unsupported AV1 bitstream",
            Av1Error::FrameTooLarge => "AV1 frame larger than the limit",
            Av1Error::OutOfMemory => "out of memory",
            Av1Error::NoSequenceHeader => "no AV1 sequence header",
            Av1Error::Other => "AV1 decoder error",
        })
    }
}

impl std::error::Error for Av1Error {}

impl From<Rav1dError> for Av1Error {
    fn from(e: Rav1dError) -> Self {
        match e {
            Rav1dError::InvalidArgument => Av1Error::InvalidData,
            Rav1dError::UnsupportedBitstream => Av1Error::Unsupported,
            Rav1dError::OutOfRange => Av1Error::FrameTooLarge,
            Rav1dError::OutOfMemory => Av1Error::OutOfMemory,
            Rav1dError::NoEntity => Av1Error::NoSequenceHeader,
            _ => Av1Error::Other,
        }
    }
}

/// Which frames are decoded and output ([`Av1DecoderSettings::decode_frame_type`]).
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum DecodeFrameType {
    /// Every frame.
    #[default]
    All,
    /// Only frames other frames refer to.
    Reference,
    /// Only intra frames (key frames included).
    Intra,
    /// Only key frames (thumbnails, a fast scrub).
    Key,
}

/// How an [`Av1Decoder`] decodes.
#[derive(Clone)]
pub struct Av1DecoderSettings {
    /// Worker threads: 0, as many as the machine has logical processors (up to 256); 1, decoded on the calling
    /// thread. (On the web: the threaded decoding module's — `kompoz web build --threads`, a cross-origin isolated
    /// page —, 0 counting its worker pool's free threads; always 1 in the app's own module, which can't start one.)
    pub threads: u32,
    /// How many frames may be decoded at once (frame threading): 0, chosen from `threads`; 1, none in parallel
    /// (the lowest latency). Up to 256.
    pub max_frame_delay: u32,
    /// Whether the stream's film grain is applied to the frames (it is part of how the content is meant to look).
    pub film_grain: bool,
    /// Which operating point of a scalable stream is decoded (0..=31).
    pub operating_point: u8,
    /// Whether every spatial layer of a scalable stream is output, or only the highest of the operating point
    /// (what a player shows).
    pub all_layers: bool,
    /// The largest frame decoded, in pixels (width × height): larger ones are an error. 0: no limit (on 32-bit
    /// targets 8192 × 8192).
    pub frame_size_limit: u32,
    /// Whether streams that break the specification in ways the decoder could still decode are refused.
    pub strict_std_compliance: bool,
    /// Whether frames that are not shown (only referenced) are output too.
    pub output_invisible_frames: bool,
    /// Which frames are decoded.
    pub decode_frame_type: DecodeFrameType,
    /// Where the decoder's diagnostics go (none: not logged).
    pub log: Option<Arc<dyn Fn(&str) + Send + Sync>>,
}

impl Default for Av1DecoderSettings {
    fn default() -> Self {
        Self {
            threads: 0,
            max_frame_delay: 0,
            film_grain: true,
            operating_point: 0,
            all_layers: false,
            frame_size_limit: 0,
            strict_std_compliance: false,
            output_invisible_frames: false,
            decode_frame_type: DecodeFrameType::All,
            log: None,
        }
    }
}

impl fmt::Debug for Av1DecoderSettings {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Av1DecoderSettings")
            .field("threads", &self.threads)
            .field("max_frame_delay", &self.max_frame_delay)
            .field("film_grain", &self.film_grain)
            .field("operating_point", &self.operating_point)
            .field("all_layers", &self.all_layers)
            .field("frame_size_limit", &self.frame_size_limit)
            .field("strict_std_compliance", &self.strict_std_compliance)
            .field("output_invisible_frames", &self.output_invisible_frames)
            .field("decode_frame_type", &self.decode_frame_type)
            .field("log", &self.log.is_some())
            .finish()
    }
}

/// Whether a decoder may start threads: everywhere but in a web module without shared memory (wasm without the
/// `atomics` target feature: the app's own module, which has no threads; the threaded decoding module has kompoz-thread's
/// workers).
const CAN_START_THREADS: bool = !cfg!(all(target_family = "wasm", not(target_feature = "atomics")));

impl Av1DecoderSettings {
    fn to_rav1d(&self) -> Result<Rav1dSettings, Av1Error> {
        let threads = if CAN_START_THREADS { self.threads } else { 1 };
        let n_threads = u16::try_from(threads).ok().and_then(InRange::new);
        let max_frame_delay = u16::try_from(self.max_frame_delay).ok().and_then(InRange::new);
        let operating_point = InRange::new(self.operating_point);
        let (Some(n_threads), Some(max_frame_delay), Some(operating_point)) =
            (n_threads, max_frame_delay, operating_point)
        else {
            return Err(Av1Error::InvalidData);
        };
        Ok(Rav1dSettings {
            n_threads,
            max_frame_delay,
            apply_grain: self.film_grain,
            operating_point,
            all_layers: self.all_layers,
            frame_size_limit: self.frame_size_limit,
            logger: self.log.clone().map(Rav1dLogger),
            strict_std_compliance: self.strict_std_compliance,
            output_invisible_frames: self.output_invisible_frames,
            decode_frame_type: match self.decode_frame_type {
                DecodeFrameType::All => Rav1dDecodeFrameType::All,
                DecodeFrameType::Reference => Rav1dDecodeFrameType::Reference,
                DecodeFrameType::Intra => Rav1dDecodeFrameType::Intra,
                DecodeFrameType::Key => Rav1dDecodeFrameType::Key,
            },
            ..Rav1dSettings::default()
        })
    }
}

/// An AV1 decoder.
///
/// Feed it with [`send_data`](Self::send_data) (a temporal unit at a time, with its presentation time), then take
/// what it has decoded with [`get_picture`](Self::get_picture) until that gives `None` (it wants more data). At the
/// end of the stream call [`drain`](Self::drain), then [`get_picture`](Self::get_picture) until `None` again. On a
/// seek, [`flush`](Self::flush).
///
/// With threads, frames are decoded on the decoder's worker threads and handed over a few frames later.
pub struct Av1Decoder {
    ctx: Arc<Rav1dContext>,
    /// Data sent while the decoder still held earlier data: given to it as it takes more.
    pending: VecDeque<Rav1dData>,
    draining: bool,
}

impl Av1Decoder {
    /// A decoder decoding as `settings` say.
    pub fn new(settings: Av1DecoderSettings) -> Result<Self, Av1Error> {
        let ctx = rav1d_open(&settings.to_rav1d()?)?;
        Ok(Self { ctx, pending: VecDeque::new(), draining: false })
    }

    /// Gives the decoder `data` (OBUs in the low-overhead bitstream format: a temporal unit, or part of one) whose
    /// frames are presented at `pts` (any unit: handed back on the [`Frame`]s as [`Frame::pts`]). The data is
    /// copied.
    pub fn send_data(&mut self, data: &[u8], pts: i64) -> Result<(), Av1Error> {
        if data.is_empty() {
            return Ok(());
        }
        let size = data.len();
        let data = CArc::wrap(CRef::Box(Box::from(data)))?;
        let data = Rav1dData { data: Some(data), m: Rav1dDataProps { timestamp: pts, size, ..Default::default() } };
        self.draining = false;
        self.pending.push_back(data);
        self.feed()
    }

    /// Gives the decoder what it can take of the pending data.
    fn feed(&mut self) -> Result<(), Av1Error> {
        while let Some(data) = self.pending.front_mut() {
            match rav1d_send_data(&self.ctx, data) {
                Ok(()) => {
                    self.pending.pop_front();
                }
                // (Decoded frames are to be taken first.)
                Err(Rav1dError::TryAgain) => {
                    // A part may have been taken: what is left stays.
                    return Ok(());
                }
                Err(e) => {
                    self.pending.pop_front();
                    return Err(e.into());
                }
            }
        }
        Ok(())
    }

    /// The next decoded frame, if one is ready; `None` when the decoder wants more data (or, after
    /// [`drain`](Self::drain), when every frame has been output).
    pub fn get_picture(&mut self) -> Result<Option<Frame>, Av1Error> {
        loop {
            let mut pic = Rav1dPicture::default();
            match rav1d_get_picture(&self.ctx, &mut pic) {
                Ok(()) => {
                    // (Data held back while this frame waited can go in now.)
                    self.feed()?;
                    return Ok(Some(Frame::new(pic)));
                }
                Err(Rav1dError::TryAgain) => {
                    if !self.pending.is_empty() {
                        let before = self.pending.len();
                        self.feed()?;
                        if self.pending.len() < before || self.pending.is_empty() {
                            continue;
                        }
                    }
                    if self.draining {
                        // (A second call in a row is the decoder's drain: it waits for its threads' frames.)
                        let mut pic = Rav1dPicture::default();
                        return match rav1d_get_picture(&self.ctx, &mut pic) {
                            Ok(()) => Ok(Some(Frame::new(pic))),
                            Err(Rav1dError::TryAgain) => Ok(None),
                            Err(e) => Err(e.into()),
                        };
                    }
                    return Ok(None);
                }
                Err(e) => return Err(e.into()),
            }
        }
    }

    /// Marks the end of the stream: [`get_picture`](Self::get_picture) then gives every frame still in the
    /// decoder (waiting for its threads) before `None`.
    pub fn drain(&mut self) {
        self.draining = true;
    }

    /// Drops every frame and all data in the decoder (a seek): what is sent next is decoded from its next key
    /// frame (or sequence header) on.
    pub fn flush(&mut self) {
        self.pending.clear();
        self.draining = false;
        rav1d_flush(&self.ctx);
    }
}

impl Drop for Av1Decoder {
    fn drop(&mut self) {
        rav1d_close(&self.ctx);
    }
}

impl fmt::Debug for Av1Decoder {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Av1Decoder").field("pending", &self.pending.len()).finish()
    }
}

/// How chroma is subsampled: log2 of the factor each way ((1, 1) for 4:2:0, (1, 0) for 4:2:2, (0, 0) for 4:4:4;
/// (1, 1) for monochrome too, as AV1 says, with no chroma planes: [`Frame::monochrome`]).
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct Subsampling {
    pub x: u8,
    pub y: u8,
}

/// Where chroma samples sit relative to luma's in each subsampled direction: centred between the luma samples they
/// cover, or co-sited with the first.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct ChromaSiting {
    pub horizontal_center: bool,
    pub vertical_center: bool,
}

/// How a frame's values are colours.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct ColorInfo {
    /// ITU-T H.273's `(colour_primaries, transfer_characteristics, matrix_coefficients)` as the sequence header gives
    /// them (2, unspecified, where it says nothing). Primaries: 1 BT.709, 9 BT.2020, 12 Display P3, ...; transfer: 1
    /// BT.709, 13 sRGB, 16 PQ (SMPTE ST 2084), 18 HLG (ARIB STD-B67), ...; matrix: 0 identity (GBR), 1 BT.709, 9
    /// BT.2020 non-constant luminance, ...
    pub h273: (u8, u8, u8),
    /// Whether the values use the full range (else limited, "TV" range).
    pub full_range: bool,
    /// Where 4:2:0 chroma sits (AV1's chroma_sample_position): `None` where the stream doesn't say.
    pub chroma_siting: Option<ChromaSiting>,
}

impl ColorInfo {
    /// Whether the transfer is PQ.
    pub const fn is_pq(&self) -> bool {
        self.h273.1 == 16
    }

    /// Whether the transfer is HLG.
    pub const fn is_hlg(&self) -> bool {
        self.h273.1 == 18
    }
}

/// HDR10's mastering display colour volume (SMPTE ST 2086), from the stream's metadata OBU.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct MasteringDisplay {
    /// Red, green and blue's chromaticities, CIE 1931 xy.
    pub primaries: [(f32, f32); 3],
    /// The white point's chromaticity, CIE 1931 xy.
    pub white_point: (f32, f32),
    /// The display's peak luminance, cd/m².
    pub max_luminance: f32,
    /// The display's black level, cd/m².
    pub min_luminance: f32,
}

/// HDR10's content light levels (CTA-861.3), from the stream's metadata OBU.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct ContentLightLevel {
    /// MaxCLL: the brightest pixel of the content, cd/m².
    pub max_content_light_level: u16,
    /// MaxFALL: the brightest frame's average, cd/m².
    pub max_frame_average_light_level: u16,
}

/// An ITU-T T.35 metadata message of the frame (HDR10+'s dynamic metadata is one), passed through as it came.
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct ItuTT35 {
    /// itu_t_t35_country_code (0xB5: the United States).
    pub country_code: u8,
    /// itu_t_t35_country_code_extension_byte (when the country code is 0xFF).
    pub country_code_extension: u8,
    /// The payload, after the country code (for HDR10+: the provider code 0x003C, the provider oriented code
    /// 0x0001, the application identifier 4, then SMPTE ST 2094-40's metadata).
    pub payload: Vec<u8>,
}

impl ItuTT35 {
    /// Whether this is HDR10+'s dynamic metadata (SMPTE ST 2094-40, application 4).
    pub fn is_hdr10_plus(&self) -> bool {
        self.country_code == 0xB5 && self.payload.len() >= 5 && self.payload[..5] == [0x00, 0x3C, 0x00, 0x01, 0x04]
    }
}

/// What a stream's sequence header says ([`parse_sequence_header`]).
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct SequenceInfo {
    /// seq_profile: 0 (Main: 8/10 bits, 4:2:0 and monochrome), 1 (High: 4:4:4), 2 (Professional: 12 bits, 4:2:2).
    pub profile: u8,
    /// The largest frame size of the sequence.
    pub max_width: u32,
    pub max_height: u32,
    /// 8, 10 or 12.
    pub bit_depth: u8,
    pub subsampling: Subsampling,
    /// Whether it has luma only (no chroma planes).
    pub monochrome: bool,
    pub color: ColorInfo,
    /// Whether the stream is one picture (an AVIF image's).
    pub still_picture: bool,
    /// How many operating points it has (more than one: a scalable stream).
    pub operating_points: u8,
}

/// The first sequence header in `data` (OBUs: an MP4 `av1C` box's configOBUs, or a stream's start), without
/// decoding: what a player looks at before choosing a decoder.
pub fn parse_sequence_header(data: &[u8]) -> Result<SequenceInfo, Av1Error> {
    let seq = rav1d_parse_sequence_header(data)?;
    Ok(SequenceInfo {
        profile: seq.profile as u8,
        max_width: seq.max_width as u32,
        max_height: seq.max_height as u32,
        bit_depth: 8 + 2 * seq.hbd,
        subsampling: subsampling(seq.layout),
        monochrome: seq.layout == Rav1dPixelLayout::I400,
        color: color_info(&seq),
        still_picture: seq.still_picture != 0,
        operating_points: seq.num_operating_points,
    })
}

fn subsampling(layout: Rav1dPixelLayout) -> Subsampling {
    match layout {
        Rav1dPixelLayout::I400 | Rav1dPixelLayout::I420 => Subsampling { x: 1, y: 1 },
        Rav1dPixelLayout::I422 => Subsampling { x: 1, y: 0 },
        Rav1dPixelLayout::I444 => Subsampling { x: 0, y: 0 },
    }
}

fn color_info(seq: &Rav1dSequenceHeader) -> ColorInfo {
    ColorInfo {
        h273: (seq.pri as u8, seq.trc as u8, seq.mtrx as u8),
        full_range: seq.color_range.is_full(),
        chroma_siting: match seq.chr as u8 {
            // Horizontally with the left luma sample, vertically between rows (H.273's chroma type 0).
            1 => Some(ChromaSiting { horizontal_center: false, vertical_center: true }),
            // With the top-left luma sample (H.273's type 2).
            2 => Some(ChromaSiting { horizontal_center: false, vertical_center: false }),
            _ => None,
        },
    }
}

/// A decoded frame's buffer: every plane, one after the other, in the decoder's pool (not copied); the buffer goes
/// back to the pool when the last clone is dropped. `AsRef<[u8]>`, `Send` and `Sync`: what a renderer takes as the
/// planes' memory as it is. Samples are `u8` at 8 bits, `u16` (native endian, the value in the low bits) at 10 and
/// 12 bits.
#[derive(Clone)]
pub struct FrameData(Rav1dPicture);

impl Deref for FrameData {
    type Target = [u8];
    fn deref(&self) -> &[u8] {
        self.0.data.as_ref().unwrap().bytes()
    }
}

impl AsRef<[u8]> for FrameData {
    fn as_ref(&self) -> &[u8] {
        self
    }
}

impl fmt::Debug for FrameData {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "FrameData({} bytes)", self.len())
    }
}

/// One plane of a [`Frame`]: where its top-left sample is in [`Frame::data`] and the bytes from a row to the next,
/// and its size in samples.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Default)]
pub struct Plane {
    pub offset: usize,
    pub stride: usize,
    pub width: u32,
    pub height: u32,
}

/// A rectangle in luma samples, from the top-left corner.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Default)]
pub struct Rect {
    pub x: u32,
    pub y: u32,
    pub width: u32,
    pub height: u32,
}

/// A decoded frame: planar YCbCr (Y, then Cb and Cr unless monochrome), top row first, in the decoder's buffer
/// ([`Frame::data`], laid out as [`Frame::planes`] say), with its colour description and HDR metadata. Cloning it is
/// cheap (the buffer is shared).
#[derive(Clone)]
pub struct Frame {
    /// The planes' bytes.
    pub data: FrameData,
    /// Y, Cb and Cr. Monochrome: Y only, the others empty (all zero).
    pub planes: [Plane; 3],
    /// The frame's size in luma samples (superres upscaled): plane 0's.
    pub width: u32,
    pub height: u32,
    /// The part of the frame shown: all of it (AV1 has no cropping; see [`Frame::render_size`]).
    pub visible: Rect,
    /// The size the frame header asks it be shown at (scaled to it; the frame's size when it says none).
    pub render_size: (u32, u32),
    /// 8, 10 or 12.
    pub bit_depth: u8,
    pub subsampling: Subsampling,
    /// Whether it has luma only.
    pub monochrome: bool,
    pub color: ColorInfo,
    /// Whether it is a key frame.
    pub keyframe: bool,
    /// Whether it is an earlier frame shown again (show_existing_frame).
    pub repeated: bool,
    /// The presentation time given with the data the frame came from ([`Av1Decoder::send_data`]).
    pub pts: i64,
    /// The spatial layer it is of (0 in a stream that isn't scalable).
    pub spatial_id: u8,
    /// HDR10's mastering display metadata, if the stream has it.
    pub mastering_display: Option<MasteringDisplay>,
    /// HDR10's content light levels, if the stream has them.
    pub content_light: Option<ContentLightLevel>,
    /// The frame's ITU-T T.35 metadata (HDR10+'s among them), as the stream gave it.
    pub itu_t35: Vec<ItuTT35>,
}

impl Frame {
    fn new(pic: Rav1dPicture) -> Self {
        let (width, height) = (pic.p.w as u32, pic.p.h as u32);
        let frame_hdr = pic.frame_hdr.as_ref().unwrap();
        let seq_hdr = pic.seq_hdr.as_ref().unwrap();
        let size = &frame_hdr.size;
        let render_size = if size.have_render_size != 0 {
            (size.render_width as u32, size.render_height as u32)
        } else {
            (width, height)
        };
        let monochrome = pic.p.layout == Rav1dPixelLayout::I400;
        let subsampling = subsampling(pic.p.layout);
        let offsets = pic.data.as_ref().unwrap().plane_offsets();
        let planes = std::array::from_fn(|i| {
            if i > 0 && monochrome {
                return Plane::default();
            }
            let (sx, sy) = if i == 0 { (0, 0) } else { (subsampling.x as u32, subsampling.y as u32) };
            Plane {
                offset: offsets[i],
                stride: pic.stride[(i != 0) as usize] as usize,
                width: (width + (1 << sx) - 1) >> sx,
                height: (height + (1 << sy) - 1) >> sy,
            }
        });
        let xy = |v: [u16; 2]| (v[0] as f32 / 65536.0, v[1] as f32 / 65536.0);
        Self {
            planes,
            width,
            height,
            visible: Rect { x: 0, y: 0, width, height },
            render_size,
            bit_depth: pic.p.bpc,
            subsampling,
            monochrome,
            color: color_info(seq_hdr),
            keyframe: frame_hdr.frame_type == Rav1dFrameType::Key,
            repeated: frame_hdr.show_existing_frame != 0,
            pts: pic.m.timestamp,
            spatial_id: frame_hdr.spatial_id,
            mastering_display: pic.mastering_display.as_ref().map(|m| MasteringDisplay {
                primaries: m.primaries.map(xy),
                white_point: xy(m.white_point),
                max_luminance: m.max_luminance as f32 / 256.0,
                min_luminance: m.min_luminance as f32 / 16384.0,
            }),
            content_light: pic.content_light.as_ref().map(|c| ContentLightLevel {
                max_content_light_level: c.max_content_light_level,
                max_frame_average_light_level: c.max_frame_average_light_level,
            }),
            itu_t35: pic
                .itut_t35
                .iter()
                .map(|t| ItuTT35 {
                    country_code: t.country_code,
                    country_code_extension: t.country_code_extension_byte,
                    payload: t.payload.to_vec(),
                })
                .collect(),
            data: FrameData(pic),
        }
    }

    /// How many planes it has (1: monochrome, else 3).
    pub fn plane_count(&self) -> usize {
        if self.monochrome {
            1
        } else {
            3
        }
    }

    /// Whether its samples are 16-bit (bit depth above 8): two bytes each in [`Frame::data`].
    pub fn is_high_bit_depth(&self) -> bool {
        self.bit_depth > 8
    }

    /// The bytes of one sample: 1 at 8 bits, 2 at 10 and 12.
    pub fn bytes_per_sample(&self) -> usize {
        if self.is_high_bit_depth() {
            2
        } else {
            1
        }
    }

    /// Row `y` (from the top) of plane `plane`, the plane's whole width, as bytes.
    pub fn row(&self, plane: usize, y: u32) -> &[u8] {
        let p = &self.planes[plane];
        assert!(y < p.height, "row {y} of a plane {} rows high", p.height);
        let start = p.offset + y as usize * p.stride;
        &self.data[start..start + p.width as usize * self.bytes_per_sample()]
    }

    /// Row `y` of plane `plane` as samples at 10 and 12 bits; `None` at 8 bits.
    pub fn row_u16(&self, plane: usize, y: u32) -> Option<&[u16]> {
        if !self.is_high_bit_depth() {
            return None;
        }
        let bytes = self.row(plane, y);
        // SAFETY: the buffer is 64-byte aligned and the planes' offsets and strides are multiples of 64: the
        // bytes are aligned for `u16`s, any of whose bit patterns are valid; `bytes.len()` is even.
        Some(unsafe { std::slice::from_raw_parts(bytes.as_ptr().cast::<u16>(), bytes.len() / 2) })
    }

    /// The frame's HDR10+ dynamic metadata (ITU-T T.35's message, whole: from the provider code on), if it has
    /// one.
    pub fn hdr10_plus(&self) -> Option<&[u8]> {
        self.itu_t35.iter().find(|t| t.is_hdr10_plus()).map(|t| &t.payload[..])
    }
}

// A frame goes to the renderer (on another thread) as its planes' memory.
static_assertions::assert_impl_all!(Frame: Send, Sync);
static_assertions::assert_impl_all!(FrameData: Send, Sync);
static_assertions::assert_impl_all!(Av1Decoder: Send);

impl fmt::Debug for Frame {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Frame")
            .field("width", &self.width)
            .field("height", &self.height)
            .field("bit_depth", &self.bit_depth)
            .field("subsampling", &self.subsampling)
            .field("monochrome", &self.monochrome)
            .field("color", &self.color)
            .field("keyframe", &self.keyframe)
            .field("pts", &self.pts)
            .finish()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_threads_asked_for_are_kept_where_threads_can_start() {
        for threads in [0, 1, 4] {
            let s = Av1DecoderSettings { threads, ..Default::default() }.to_rav1d().unwrap();
            let want = if CAN_START_THREADS { threads as u16 } else { 1 };
            assert_eq!(s.n_threads.get(), want, "{threads}");
        }
    }
}
