//! Decoded pictures: planar YUV (or GBR) planes of 8-bit or 16-bit samples in one buffer, shared (an [`Arc`])
//! between the decoder's reference slots and the frames it hands out, so a frame is handed out without a copy.

use std::sync::Arc;

/// How a frame's chroma planes are subsampled.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum ChromaSampling {
    /// Half width, half height (VP8's only format; VP9 profiles 0 and 2).
    Cs420,
    /// Half width, full height (VP9 profiles 1 and 3).
    Cs422,
    /// Full width, half height (VP9 profiles 1 and 3).
    Cs440,
    /// Full width, full height (VP9 profiles 1 and 3; also its RGB, stored G, B, R).
    Cs444,
}

impl ChromaSampling {
    /// From VP9's subsampling_x / subsampling_y.
    pub(crate) fn from_xy(x: bool, y: bool) -> ChromaSampling {
        match (x, y) {
            (true, true) => ChromaSampling::Cs420,
            (true, false) => ChromaSampling::Cs422,
            (false, true) => ChromaSampling::Cs440,
            (false, false) => ChromaSampling::Cs444,
        }
    }

    /// (subsampling_x, subsampling_y): the shifts a luma size is turned into a chroma size by.
    pub const fn shifts(self) -> (u32, u32) {
        match self {
            ChromaSampling::Cs420 => (1, 1),
            ChromaSampling::Cs422 => (1, 0),
            ChromaSampling::Cs440 => (0, 1),
            ChromaSampling::Cs444 => (0, 0),
        }
    }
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
    /// Its H.273 MatrixCoefficients code point (what a player's colour setup takes): 2 (unspecified) when unknown.
    pub const fn h273_matrix(self) -> u8 {
        match self {
            ColorSpace::Unknown | ColorSpace::Reserved => 2,
            ColorSpace::Bt601 => 5,
            ColorSpace::Bt709 => 1,
            ColorSpace::Smpte170 => 6,
            ColorSpace::Smpte240 => 7,
            ColorSpace::Bt2020 => 9,
            ColorSpace::Srgb => 0,
        }
    }
}

/// A frame's colour description as the bitstream gives it.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct ColorInfo {
    pub space: ColorSpace,
    /// Full range (0..=2^bits-1) samples, else studio (limited) range.
    pub full_range: bool,
}

/// Where a plane starts in [`Frame::data`] and its rows' pitch, both in bytes (a 16-bit sample is two bytes,
/// little-endian, its value in the low bits).
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Default)]
pub struct PlaneLayout {
    pub offset: usize,
    pub stride: usize,
}

/// A sample type planes are stored in: `u8` (8-bit streams) or `u16` (10- and 12-bit VP9).
pub(crate) trait Pixel: Copy + Default + Send + Sync + PartialEq + std::fmt::Debug + 'static {
    fn get(self) -> i32;
    /// `v` as a sample (the caller has clamped it to the bit depth's range).
    fn put(v: i32) -> Self;
    fn planes(data: &FrameData) -> Option<&Planes<Self>>;
    fn planes_mut(data: &mut FrameData) -> Option<&mut Planes<Self>>;
    fn wrap(planes: Planes<Self>) -> FrameData;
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
    fn planes(data: &FrameData) -> Option<&Planes<u8>> {
        match data {
            FrameData::U8(p) => Some(p),
            FrameData::U16(_) => None,
        }
    }
    fn planes_mut(data: &mut FrameData) -> Option<&mut Planes<u8>> {
        match data {
            FrameData::U8(p) => Some(p),
            FrameData::U16(_) => None,
        }
    }
    fn wrap(planes: Planes<u8>) -> FrameData {
        FrameData::U8(planes)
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
    fn planes(data: &FrameData) -> Option<&Planes<u16>> {
        match data {
            FrameData::U16(p) => Some(p),
            FrameData::U8(_) => None,
        }
    }
    fn planes_mut(data: &mut FrameData) -> Option<&mut Planes<u16>> {
        match data {
            FrameData::U16(p) => Some(p),
            FrameData::U8(_) => None,
        }
    }
    fn wrap(planes: Planes<u16>) -> FrameData {
        FrameData::U16(planes)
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
pub(crate) enum FrameData {
    U8(Planes<u8>),
    U16(Planes<u16>),
}

impl FrameData {
    fn bytes(&self) -> &[u8] {
        match self {
            FrameData::U8(p) => &p.data,
            FrameData::U16(p) => u16_bytes(&p.data),
        }
    }

    fn sample_bytes(&self) -> usize {
        match self {
            FrameData::U8(_) => 1,
            FrameData::U16(_) => 2,
        }
    }

    fn offset_stride(&self, plane: usize) -> (usize, usize) {
        match self {
            FrameData::U8(p) => (p.offset[plane], p.stride[plane]),
            FrameData::U16(p) => (p.offset[plane], p.stride[plane]),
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
    free: Vec<Arc<FrameData>>,
}

impl FramePool {
    /// A buffer of the shape asked for, owned by the caller until it is shared.
    pub fn take<T: Pixel>(&mut self, width: usize, height: usize, ss: (u32, u32)) -> Arc<FrameData> {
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
    pub fn give(&mut self, buf: &Arc<FrameData>) {
        if self.free.len() >= 24 {
            // An app holding many frames: forget the oldest it holds (freed when it lets them go).
            self.free.remove(0);
        }
        if !self.free.iter().any(|b| Arc::ptr_eq(b, buf)) {
            self.free.push(buf.clone());
        }
    }
}

/// A decoded, displayable picture: `width` x `height` samples of luma, chroma subsampled as [`Frame::sampling`]
/// says, in three planes of one buffer ([`Frame::data`], laid out as [`Frame::plane_layout`] says). Cloning it is
/// cheap (the buffer is shared); the decoder never writes to a buffer a frame still holds.
///
/// It is what a GPU video frame's planes path takes as it is: `data` (it is `AsRef<[u8]>`, `Send` and `Sync`) and
/// the three layouts, as I420 (8-bit 4:2:0) or I010-style 16-bit samples with the value in the low bits.
#[derive(Clone)]
pub struct Frame {
    pub(crate) data: Arc<FrameData>,
    pub(crate) width: u32,
    pub(crate) height: u32,
    pub(crate) render_width: u32,
    pub(crate) render_height: u32,
    pub(crate) bit_depth: u8,
    pub(crate) sampling: ChromaSampling,
    pub(crate) color: ColorInfo,
    pub(crate) keyframe: bool,
}

impl std::fmt::Debug for Frame {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Frame")
            .field("width", &self.width)
            .field("height", &self.height)
            .field("bit_depth", &self.bit_depth)
            .field("sampling", &self.sampling)
            .field("color", &self.color)
            .field("keyframe", &self.keyframe)
            .finish()
    }
}

impl Frame {
    /// The picture's width in luma samples.
    pub fn width(&self) -> u32 {
        self.width
    }

    /// The picture's height in luma samples.
    pub fn height(&self) -> u32 {
        self.height
    }

    /// The size the stream asks it be shown at (VP9's render_size; else its own size).
    pub fn render_size(&self) -> (u32, u32) {
        (self.render_width, self.render_height)
    }

    /// 8, 10 or 12.
    pub fn bit_depth(&self) -> u8 {
        self.bit_depth
    }

    /// Whether its samples are 16-bit (bit depth above 8): two bytes each in [`Frame::data`].
    pub fn is_high_bit_depth(&self) -> bool {
        matches!(*self.data, FrameData::U16(_))
    }

    pub fn sampling(&self) -> ChromaSampling {
        self.sampling
    }

    pub fn color(&self) -> ColorInfo {
        self.color
    }

    /// Whether it was coded as a key (intra-only refresh) frame.
    pub fn is_keyframe(&self) -> bool {
        self.keyframe
    }

    /// The size of plane `plane` (0: Y, 1: U (Cb), 2: V (Cr)) in samples (chroma rounded up).
    pub fn plane_size(&self, plane: usize) -> (u32, u32) {
        if plane == 0 {
            (self.width, self.height)
        } else {
            let (sx, sy) = self.sampling.shifts();
            ((self.width + (1 << sx) - 1) >> sx, (self.height + (1 << sy) - 1) >> sy)
        }
    }

    /// All planes' bytes.
    pub fn data(&self) -> &[u8] {
        self.data.bytes()
    }

    /// Where plane `plane` starts in [`Frame::data`] and its pitch, in bytes.
    pub fn plane_layout(&self, plane: usize) -> PlaneLayout {
        let (offset, stride) = self.data.offset_stride(plane);
        let b = self.data.sample_bytes();
        PlaneLayout { offset: offset * b, stride: stride * b }
    }

    /// Row `y` of an 8-bit frame's plane (its visible samples), or `None` if the frame is 16-bit.
    pub fn row_u8(&self, plane: usize, y: u32) -> Option<&[u8]> {
        let FrameData::U8(p) = &*self.data else { return None };
        let (w, h) = self.plane_size(plane);
        if y >= h {
            return None;
        }
        let start = p.offset[plane] + p.stride[plane] * y as usize;
        Some(&p.data[start..start + w as usize])
    }

    /// Row `y` of a 16-bit frame's plane (its visible samples), or `None` if the frame is 8-bit.
    pub fn row_u16(&self, plane: usize, y: u32) -> Option<&[u16]> {
        let FrameData::U16(p) = &*self.data else { return None };
        let (w, h) = self.plane_size(plane);
        if y >= h {
            return None;
        }
        let start = p.offset[plane] + p.stride[plane] * y as usize;
        Some(&p.data[start..start + w as usize])
    }

    /// The visible samples, plane after plane, row after row, without padding: 8-bit frames one byte per sample,
    /// 16-bit ones two (little-endian) — what `ffmpeg -f rawvideo` writes for the same pixel format.
    pub fn to_packed_bytes(&self) -> Vec<u8> {
        let mut out = Vec::new();
        for plane in 0..3 {
            let (_, h) = self.plane_size(plane);
            for y in 0..h {
                if let Some(row) = self.row_u8(plane, y) {
                    out.extend_from_slice(row);
                } else if let Some(row) = self.row_u16(plane, y) {
                    for v in row {
                        out.extend_from_slice(&v.to_le_bytes());
                    }
                }
            }
        }
        out
    }
}

impl AsRef<[u8]> for Frame {
    fn as_ref(&self) -> &[u8] {
        self.data()
    }
}
