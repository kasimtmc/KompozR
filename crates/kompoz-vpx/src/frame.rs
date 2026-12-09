//! Decoded pictures: planar YUV (or GBR) planes of 8-bit or 16-bit samples in one buffer, shared (an [`Arc`])
//! between the decoder's reference slots and the frames it hands out, so a frame is handed out without a copy.

use std::sync::Arc;

/// How chroma is subsampled: log2 of the factor each way ((1, 1) for 4:2:0, (1, 0) for 4:2:2, (0, 1) for 4:4:0,
/// (0, 0) for 4:4:4).
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct Subsampling {
    pub x: u8,
    pub y: u8,
}

/// The colour space a stream says its samples are in (VP9's `color_space`; VP8 has BT.601 only).
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum ColorSpace {
    /// Not said (VP9's CS_UNKNOWN): players guess from the picture's size.
    Unknown,
    /// ITU-R BT.601.
    Bt601,
    /// ITU-R BT.709.
    Bt709,
    /// SMPTE 170M (BT.601's matrix).
    Smpte170,
    /// SMPTE 240M.
    Smpte240,
    /// ITU-R BT.2020 (non-constant luminance).
    Bt2020,
    /// VP9's reserved value.
    Reserved,
    /// sRGB: the planes are G, B and R, not YUV (VP9 profiles 1 and 3, 4:4:4 only).
    Srgb,
}

impl ColorSpace {
    /// ITU-T H.273's `(colour_primaries, transfer_characteristics, matrix_coefficients)` for it. VP8 and VP9 say
    /// the matrix only, so primaries and transfer are 2 (unspecified; a container's colour description may say
    /// them), except sRGB, which defines all three.
    pub const fn h273(self) -> (u8, u8, u8) {
        match self {
            ColorSpace::Unknown | ColorSpace::Reserved => (2, 2, 2),
            ColorSpace::Bt601 => (2, 2, 5),
            ColorSpace::Bt709 => (2, 2, 1),
            ColorSpace::Smpte170 => (2, 2, 6),
            ColorSpace::Smpte240 => (2, 2, 7),
            ColorSpace::Bt2020 => (2, 2, 9),
            ColorSpace::Srgb => (1, 13, 0),
        }
    }
}

/// Where chroma samples sit relative to luma's in each subsampled direction: centred between the luma samples
/// they cover, or co-sited with the first. VP8 and VP9 do not say (a container may: WebM's `ChromaSitingHorz` /
/// `ChromaSitingVert`); the decoders report the usual assumption for them, MPEG-2's: co-sited horizontally,
/// centred vertically.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct ChromaSiting {
    pub horizontal_center: bool,
    pub vertical_center: bool,
}

/// How a frame's values are colours.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct ColorInfo {
    pub space: ColorSpace,
    /// Whether the values use the full range (0..=2^bits-1), else studio range (Y' 16..235 at 8 bits).
    pub full_range: bool,
    /// ITU-T H.273's `(colour_primaries, transfer_characteristics, matrix_coefficients)` for it.
    pub h273: (u8, u8, u8),
    pub chroma_siting: ChromaSiting,
}

impl ColorInfo {
    pub(crate) fn new(space: ColorSpace, full_range: bool, ss: (u8, u8)) -> ColorInfo {
        ColorInfo {
            space,
            full_range,
            h273: space.h273(),
            chroma_siting: ChromaSiting { horizontal_center: false, vertical_center: ss.1 == 1 },
        }
    }
}

/// One plane of a [`Frame`]: where its top-left sample is in [`Frame::data`] and the bytes from a row to the next
/// (a 16-bit sample is two bytes, little-endian, its value in the low bits), and its size in samples (the whole
/// coded plane; [`Frame::visible`] says what is shown).
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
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

/// A frame's samples: one buffer holding its three planes, 8-bit samples one byte each, deeper ones two bytes
/// (little-endian `u16`, the value in the low bits). Shared: cloning it is cheap, and the decoder reuses the buffer
/// once no clone is left (it never writes to a buffer a frame still holds). Implements `AsRef<[u8]>`, so it can be
/// handed to a renderer as the planes' bytes as it is.
#[derive(Clone)]
pub struct FrameData(pub(crate) Arc<Samples>);

impl std::ops::Deref for FrameData {
    type Target = [u8];
    fn deref(&self) -> &[u8] {
        self.0.bytes()
    }
}

impl AsRef<[u8]> for FrameData {
    fn as_ref(&self) -> &[u8] {
        self.0.bytes()
    }
}

impl std::fmt::Debug for FrameData {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "FrameData({} bytes)", self.0.bytes().len())
    }
}

impl FrameData {
    /// The samples as `u16`s, for a frame deeper than 8 bits (`None` for an 8-bit one).
    pub fn samples_u16(&self) -> Option<&[u16]> {
        match &*self.0 {
            Samples::U16(p) => Some(&p.data),
            Samples::U8(_) => None,
        }
    }
}

/// A sample type planes are stored in: `u8` (8-bit streams) or `u16` (10- and 12-bit VP9).
pub(crate) trait Pixel: Copy + Default + Send + Sync + PartialEq + std::fmt::Debug + 'static {
    fn get(self) -> i32;
    /// `v` as a sample (the caller has clamped it to the bit depth's range).
    fn put(v: i32) -> Self;
    fn planes(data: &Samples) -> Option<&Planes<Self>>;
    fn planes_mut(data: &mut Samples) -> Option<&mut Planes<Self>>;
    fn wrap(planes: Planes<Self>) -> Samples;
}

impl Pixel for u8 {
    #[inline(always)]
    fn get(self) -> i32 {
        self as i32
    }
    #[inline(always)]
    fn put(v: i32) -> Self {
        v as u8
    }
    fn planes(data: &Samples) -> Option<&Planes<u8>> {
        match data {
            Samples::U8(p) => Some(p),
            Samples::U16(_) => None,
        }
    }
    fn planes_mut(data: &mut Samples) -> Option<&mut Planes<u8>> {
        match data {
            Samples::U8(p) => Some(p),
            Samples::U16(_) => None,
        }
    }
    fn wrap(planes: Planes<u8>) -> Samples {
        Samples::U8(planes)
    }
}

impl Pixel for u16 {
    #[inline(always)]
    fn get(self) -> i32 {
        self as i32
    }
    #[inline(always)]
    fn put(v: i32) -> Self {
        v as u16
    }
    fn planes(data: &Samples) -> Option<&Planes<u16>> {
        match data {
            Samples::U16(p) => Some(p),
            Samples::U8(_) => None,
        }
    }
    fn planes_mut(data: &mut Samples) -> Option<&mut Planes<u16>> {
        match data {
            Samples::U16(p) => Some(p),
            Samples::U8(_) => None,
        }
    }
    fn wrap(planes: Planes<u16>) -> Samples {
        Samples::U16(planes)
    }
}

/// Three planes in one allocation; sizes and offsets in samples.
#[derive(Clone, Debug)]
pub(crate) struct Planes<T> {
    pub data: Vec<T>,
    pub offset: [usize; 3],
    pub stride: [usize; 3],
    /// The planes' allocated (decodable) sizes.
    pub width: [usize; 3],
    pub height: [usize; 3],
}

impl<T: Pixel> Planes<T> {
    /// Planes of `width` x `height` luma samples (already aligned as the codec decodes them), chroma shifted by
    /// `ss`, each row padded to a multiple of 16 samples (SIMD-friendly, and a GPU upload's alignment).
    pub fn new(width: usize, height: usize, ss: (u32, u32)) -> Planes<T> {
        let cw = (width + (1 << ss.0) - 1) >> ss.0;
        let ch = (height + (1 << ss.1) - 1) >> ss.1;
        let width_ = [width, cw, cw];
        let height_ = [height, ch, ch];
        let stride = width_.map(|w| (w + 15) & !15);
        let mut offset = [0; 3];
        let mut total = 0;
        for i in 0..3 {
            offset[i] = total;
            total += stride[i] * height_[i];
        }
        Planes { data: vec![T::default(); total], offset, stride, width: width_, height: height_ }
    }

    pub fn same_shape(&self, width: usize, height: usize, ss: (u32, u32)) -> bool {
        let cw = (width + (1 << ss.0) - 1) >> ss.0;
        let ch = (height + (1 << ss.1) - 1) >> ss.1;
        self.width == [width, cw, cw] && self.height == [height, ch, ch]
    }

    #[inline]
    pub fn plane(&self, p: usize) -> &[T] {
        let end = if p == 2 { self.data.len() } else { self.offset[p + 1] };
        &self.data[self.offset[p]..end]
    }

    /// The three planes, mutable at once.
    pub fn planes_mut(&mut self) -> [&mut [T]; 3] {
        let (a, rest) = self.data.split_at_mut(self.offset[1]);
        let (b, c) = rest.split_at_mut(self.offset[2] - self.offset[1]);
        [a, b, c]
    }
}

/// A decoded picture's sample storage.
#[derive(Clone, Debug)]
pub(crate) enum Samples {
    U8(Planes<u8>),
    U16(Planes<u16>),
}

impl Samples {
    fn bytes(&self) -> &[u8] {
        match self {
            Samples::U8(p) => &p.data,
            Samples::U16(p) => u16_bytes(&p.data),
        }
    }

    fn sample_bytes(&self) -> usize {
        match self {
            Samples::U8(_) => 1,
            Samples::U16(_) => 2,
        }
    }

    /// Plane `plane`'s offset and row pitch in bytes.
    fn offset_stride_bytes(&self, plane: usize) -> (usize, usize) {
        let b = self.sample_bytes();
        match self {
            Samples::U8(p) => (p.offset[plane] * b, p.stride[plane] * b),
            Samples::U16(p) => (p.offset[plane] * b, p.stride[plane] * b),
        }
    }
}

/// The bytes of 16-bit samples, in memory order (little-endian on every target KompozR runs on).
fn u16_bytes(s: &[u16]) -> &[u8] {
    // SAFETY: `u8` has alignment 1 and every bit pattern is a valid `u8`; the slice covers exactly the memory of `s`
    // (`size_of_val` bytes) and borrows it for the same lifetime, so it is neither written nor freed meanwhile.
    unsafe { std::slice::from_raw_parts(s.as_ptr().cast::<u8>(), std::mem::size_of_val(s)) }
}

/// A buffer pool: decoding writes into a buffer nobody else holds (its `Arc` unique), reused when its shape fits.
#[derive(Default)]
pub(crate) struct FramePool {
    free: Vec<Arc<Samples>>,
}

impl FramePool {
    /// A buffer of the shape asked for, owned by the caller until it is shared.
    pub fn take<T: Pixel>(&mut self, width: usize, height: usize, ss: (u32, u32)) -> Arc<Samples> {
        // Buffers of another shape nobody holds are let go (a size change); those someone holds (a frame the app
        // keeps, a reference slot) stay, to be reused once let go.
        let mut found = None;
        let mut i = 0;
        while i < self.free.len() {
            let unique = Arc::strong_count(&self.free[i]) == 1 && Arc::weak_count(&self.free[i]) == 0;
            let fits = T::planes(&self.free[i]).is_some_and(|p| p.same_shape(width, height, ss));
            if unique && fits && found.is_none() {
                found = Some(self.free.swap_remove(i));
            } else if unique && !fits {
                self.free.swap_remove(i);
            } else {
                i += 1;
            }
        }
        found.unwrap_or_else(|| Arc::new(T::wrap(Planes::new(width, height, ss))))
    }

    /// Keeps a buffer to reuse once nobody else holds it.
    pub fn give(&mut self, buf: &Arc<Samples>) {
        if self.free.len() >= 24 {
            // An app holding many frames: forget the oldest it holds (freed when it lets them go).
            self.free.remove(0);
        }
        if !self.free.iter().any(|b| Arc::ptr_eq(b, buf)) {
            self.free.push(buf.clone());
        }
    }
}

/// A decoded frame: planar Y'CbCr (or G, B, R for VP9's sRGB), top row first, all three planes in one shared
/// buffer. A GPU video frame's planes path takes `data` and `planes` as they are (I420 for 8-bit 4:2:0; 16-bit
/// samples with the value in the low bits for 10 and 12 bits).
#[derive(Clone, Debug)]
pub struct Frame {
    /// The three planes' bytes (Y', Cb, Cr) as [`Frame::planes`] lay them out.
    pub data: FrameData,
    pub planes: [Plane; 3],
    /// The coded frame's size (plane 0's).
    pub width: u32,
    pub height: u32,
    /// The picture region: the part of the coded frame shown (VP8 and VP9 show it all).
    pub visible: Rect,
    /// The bits of a sample's value: 8, or 10 or 12 (VP9 profiles 2 and 3; two bytes a sample).
    pub bit_depth: u8,
    pub subsampling: Subsampling,
    pub color: ColorInfo,
    /// The pixel aspect ratio: (1, 1) (VP8 and VP9 do not code one; a container may).
    pub pixel_aspect: (u32, u32),
    /// The size VP9's `render_size` asks the picture be shown at (scaled to it); the coded size if not said.
    pub render_size: (u32, u32),
    /// Whether this is a key (intra) frame.
    pub keyframe: bool,
    /// Whether this frame is the previous one again (an empty packet: a dropped frame the encoder repeated).
    pub repeated: bool,
}

impl Frame {
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn new(
        samples: Arc<Samples>,
        width: u32,
        height: u32,
        bit_depth: u8,
        ss: (u8, u8),
        space: ColorSpace,
        full_range: bool,
        render_size: (u32, u32),
        keyframe: bool,
    ) -> Frame {
        let planes = std::array::from_fn(|p| {
            let (offset, stride) = samples.offset_stride_bytes(p);
            let (sx, sy) = if p > 0 { (ss.0 as u32, ss.1 as u32) } else { (0, 0) };
            Plane { offset, stride, width: (width + (1 << sx) - 1) >> sx, height: (height + (1 << sy) - 1) >> sy }
        });
        Frame {
            data: FrameData(samples),
            planes,
            width,
            height,
            visible: Rect { x: 0, y: 0, width, height },
            bit_depth,
            subsampling: Subsampling { x: ss.0, y: ss.1 },
            color: ColorInfo::new(space, full_range, ss),
            pixel_aspect: (1, 1),
            render_size,
            keyframe,
            repeated: false,
        }
    }

    /// Row `y` (from the top) of plane `plane`, the plane's whole width, as bytes (two a sample above 8 bits).
    pub fn row(&self, plane: usize, y: u32) -> &[u8] {
        let p = &self.planes[plane];
        let bytes = if self.bit_depth > 8 { 2 } else { 1 };
        let start = p.offset + y as usize * p.stride;
        &self.data[start..start + p.width as usize * bytes]
    }

    /// Row `y` of plane `plane` as samples, for a frame deeper than 8 bits (`None` for an 8-bit one).
    pub fn row_u16(&self, plane: usize, y: u32) -> Option<&[u16]> {
        let s = self.data.samples_u16()?;
        let p = &self.planes[plane];
        let start = (p.offset + y as usize * p.stride) / 2;
        Some(&s[start..start + p.width as usize])
    }

    /// The visible part of plane `plane` (as [`Frame::visible`] says, its chroma rounded outwards): `(x, y, width,
    /// height)` in that plane's samples.
    pub fn visible_in_plane(&self, plane: usize) -> (u32, u32, u32, u32) {
        let v = self.visible;
        if plane == 0 {
            return (v.x, v.y, v.width, v.height);
        }
        let (sx, sy) = (self.subsampling.x as u32, self.subsampling.y as u32);
        let (x0, y0) = (v.x >> sx, v.y >> sy);
        let (x1, y1) = ((v.x + v.width + (1 << sx) - 1) >> sx, (v.y + v.height + (1 << sy) - 1) >> sy);
        (x0, y0, x1 - x0, y1 - y0)
    }

    /// The visible part's samples, packed plane after plane (Y', Cb, Cr) without padding, two bytes (little-endian)
    /// a sample above 8 bits: FFmpeg's `rawvideo` layout of the frame (what tests compare with).
    pub fn to_packed_visible(&self) -> Vec<u8> {
        let bytes = if self.bit_depth > 8 { 2 } else { 1 };
        let mut out = Vec::new();
        for plane in 0..3 {
            let (x, y, width, height) = self.visible_in_plane(plane);
            for row in y..y + height {
                out.extend_from_slice(&self.row(plane, row)[x as usize * bytes..(x + width) as usize * bytes]);
            }
        }
        out
    }
}
