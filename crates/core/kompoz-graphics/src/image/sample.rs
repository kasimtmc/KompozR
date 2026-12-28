//! What size an image is decoded at for the size it is wanted at, and scaling one down.

use super::bitmap::ImageBitmap;

/// The size an image is wanted at, in pixels (0: any), as Coil's size and scale: a bigger image may be decoded
/// smaller, by a power of two, but never below it, still filling it one way (`fill` false, as a fitted image does)
/// or both ways (`fill` true, as a cropped one). And the most it is decoded to each way, `max_width` x `max_height`
/// (Coil's `maxBitmapSize`): [`MAX_IMAGE_DIMENSION`] by default, as Coil's, for images shown on the screen; 0 or
/// less: none that way, the image at its full size (Coil's `maxBitmapSize(Size.ORIGINAL)`, BitmapFactory's
/// `inSampleSize = 1`; see [`original`](ImageRequestSize::original)) — up to what a bitmap holds
/// ([`MAX_BITMAP_DIMENSION`], [`MAX_BITMAP_PIXELS`]).
///
/// `jpeg_dct_scaling` (false by default): a JPEG that is decoded smaller is scaled down to 1/2, 1/4 or 1/8 as it is
/// decoded (smaller inverse DCTs, as libjpeg's `scale_denom` and Android's `inSampleSize`), rather than decoded at its
/// full size and averaged as its rows come: several times as fast, to the same size, the pixels a little different.
///
/// `allow_hdr` (false by default): an Ultra HDR JPEG keeps its gain map ([`ImageBitmap::gainmap`]), and is drawn brighter
/// than SDR white where the display shows that.
///
/// `allow_animation` (false by default): an animated GIF or WebP keeps its other frames too
/// ([`ImageBitmap::animation`]), as its file.
///
/// `exact` (false by default; Coil's `Precision.EXACT`): the image comes out at exactly the size that meets the one
/// wanted ([`exact_image_size`]: its own scaled by one factor, to fit in it or fill it, up too), rather than at the
/// power of two at or above it: decoded smaller by a power of two first, as without it, then resampled (an area
/// average down, bilinear up, weighted by alpha as [`scale_down`] is).
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct ImageRequestSize {
    pub width: i32,
    pub height: i32,
    pub fill: bool,
    pub max_width: i32,
    pub max_height: i32,
    pub jpeg_dct_scaling: bool,
    pub allow_hdr: bool,
    pub allow_animation: bool,
    pub exact: bool,
}

/// Any size, at most [`MAX_IMAGE_DIMENSION`] each way.
impl Default for ImageRequestSize {
    fn default() -> ImageRequestSize {
        ImageRequestSize::new(0, 0, false)
    }
}

impl ImageRequestSize {
    /// At most [`MAX_IMAGE_DIMENSION`] each way.
    pub const fn new(width: i32, height: i32, fill: bool) -> ImageRequestSize {
        ImageRequestSize {
            width,
            height,
            fill,
            max_width: MAX_IMAGE_DIMENSION,
            max_height: MAX_IMAGE_DIMENSION,
            jpeg_dct_scaling: false,
            allow_hdr: false,
            allow_animation: false,
            exact: false,
        }
    }

    /// The whole image at its full size, however big (BitmapFactory's `decodeFile` with `inSampleSize = 1`; Coil's
    /// `Size.ORIGINAL` with `maxBitmapSize(Size.ORIGINAL)`): for editing and saving a photo, not for showing it (a
    /// bitmap bigger than the GPU's textures is drawn in tiles).
    pub const fn original() -> ImageRequestSize {
        ImageRequestSize::new(0, 0, false).with_max_size(0, 0)
    }

    /// The same at most `max_width` x `max_height` (0 or less: none that way).
    pub const fn with_max_size(self, max_width: i32, max_height: i32) -> ImageRequestSize {
        ImageRequestSize { max_width, max_height, ..self }
    }

    /// The same with a JPEG scaled down as it is decoded, or not.
    pub const fn with_jpeg_dct_scaling(self, enable: bool) -> ImageRequestSize {
        ImageRequestSize { jpeg_dct_scaling: enable, ..self }
    }

    /// The same with an Ultra HDR picture's gain map, or without.
    pub const fn with_allow_hdr(self, enable: bool) -> ImageRequestSize {
        ImageRequestSize { allow_hdr: enable, ..self }
    }

    /// The same with an animated picture's other frames, or without.
    pub const fn with_allow_animation(self, enable: bool) -> ImageRequestSize {
        ImageRequestSize { allow_animation: enable, ..self }
    }

    /// The same at exactly the size asked for (Coil's `Precision.EXACT`), or at a power of two at or above it
    /// (`Precision.INEXACT`, the default).
    pub const fn with_exact(self, enable: bool) -> ImageRequestSize {
        ImageRequestSize { exact: enable, ..self }
    }

    /// No size: the whole image wanted.
    pub const fn any(&self) -> bool {
        self.width <= 0 && self.height <= 0
    }
}

/// The most pixels an image is decoded to each way by default (a request's `max_width` and `max_height`), as Coil's
/// `maxBitmapSize` (4096 x 4096): what is shown on the screen, a texture each.
pub const MAX_IMAGE_DIMENSION: i32 = 4096;

/// The most pixels a bitmap is each way (Android's bitmaps reach as far as memory does; a JPEG's 65535).
pub const MAX_BITMAP_DIMENSION: i32 = 32768;

/// The most pixels a bitmap has in all: 2^28 (1 GiB of RGBA), a 268-megapixel photo.
pub const MAX_BITMAP_PIXELS: i64 = 1 << 28;

/// How much the image would be scaled to meet the size (below 1: it is bigger than needed).
fn scale_for(width: i32, height: i32, size: ImageRequestSize) -> f64 {
    let (sx, sy) = (size.width as f64 / width as f64, size.height as f64 / height as f64);
    if size.any() {
        1.0
    } else if size.width <= 0 {
        sy
    } else if size.height <= 0 {
        sx
    } else if size.fill {
        sx.max(sy)
    } else {
        sx.min(sy)
    }
}

/// How much a `width` x `height` image can be scaled down for `size`: 1, 2, 4, ... And at least so far that it is
/// at most the size's `max_width` x `max_height` ([`MAX_IMAGE_DIMENSION`] each way by default), and no bigger than a
/// bitmap can be ([`MAX_BITMAP_DIMENSION`], [`MAX_BITMAP_PIXELS`]).
pub fn image_sample_size(width: i32, height: i32, size: ImageRequestSize) -> i32 {
    if width <= 0 || height <= 0 {
        return 1;
    }
    let scale = scale_for(width, height, size);
    let mut sample: i32 = 1;
    // 1/(2 sample) of it is still enough.
    while sample < 1 << 16 && scale * sample as f64 * 2.0 <= 1.0 {
        sample *= 2;
    }
    let sampled = |n: i32, sample: i32| (n as i64 + sample as i64 - 1) / sample as i64;
    let cap = |max: i32| if max > 0 { max.min(MAX_BITMAP_DIMENSION) } else { MAX_BITMAP_DIMENSION } as i64;
    let over = |sample: i32| {
        let (w, h) = (sampled(width, sample), sampled(height, sample));
        w > cap(size.max_width) || h > cap(size.max_height) || w * h > MAX_BITMAP_PIXELS
    };
    while sample < 1 << 16 && over(sample) {
        sample *= 2;
    }
    sample
}

/// The size a `width` x `height` image (as shown) comes out at for an [`exact`](ImageRequestSize::exact) `size`
/// (Coil's `DecodeUtils.computeDstSize`): scaled by one factor so that it fits in the size asked for, or fills it
/// (`fill`; a side of 0 or less left out), up too; then down again where that is past its `max_width` x `max_height`
/// or what a bitmap holds. Each side rounded, at least 1. None where nothing is asked for (any size: the image's
/// own, or a power of two below it for its maximum) or for an empty image.
pub fn exact_image_size(width: i32, height: i32, size: ImageRequestSize) -> Option<(i32, i32)> {
    if width <= 0 || height <= 0 || size.any() {
        return None;
    }
    let (w, h) = (width as f64, height as f64);
    let mut scale = scale_for(width, height, size);
    let cap = |max: i32| if max > 0 { max.min(MAX_BITMAP_DIMENSION) } else { MAX_BITMAP_DIMENSION } as f64;
    scale = scale.min(cap(size.max_width) / w).min(cap(size.max_height) / h);
    scale = scale.min((MAX_BITMAP_PIXELS as f64 / (w * h)).sqrt());
    let side = |n: f64| ((n * scale).round() as i64).clamp(1, MAX_BITMAP_DIMENSION as i64) as i32;
    Some((side(w), side(h)))
}

/// Whether a `width` x `height` image is big enough for `size` (never for any size: that one wants the whole
/// image).
pub fn image_covers(width: i32, height: i32, size: ImageRequestSize) -> bool {
    width > 0 && height > 0 && !size.any() && scale_for(width, height, size) <= 1.0 + 1e-9
}

/// The image 1/`sample` the size (rounded up), each pixel the average of the ones it covers, weighted by their
/// alpha (a transparent one adds no color): for decoders that can't scale down as they decode. A sample of 1 or
/// less: the image itself.
pub fn scale_down(image: &ImageBitmap, sample: i32) -> ImageBitmap {
    if sample <= 1 {
        return image.clone();
    }
    let (w, h) = (image.width() as usize, image.height() as usize);
    // (A picture in colors of its own stays in them.)
    let (pixels, colors) = match image.cpu_copy() {
        (_, rgba, _, Some(colors)) => (rgba, Some(colors)),
        _ => (image.pixels(), None),
    };
    scale_down_rgba(w, h, &pixels, sample as usize)
        .and_then(|(ow, oh, out)| ImageBitmap::from_pixels_in(ow as i32, oh as i32, out, colors))
        // (its gain map as it is: stretched over it, whatever its size)
        .inspect(|scaled| scaled.set_gainmap(image.gainmap()))
        .unwrap_or_else(|| image.clone())
}

/// `w` x `h` straight RGBA pixels 1/`sample` the size, as [`scale_down`] makes them.
pub(super) fn scale_down_rgba(w: usize, h: usize, input: &[u8], sample: usize) -> Option<(usize, usize, Vec<u8>)> {
    if w == 0 || h == 0 || sample == 0 || input.len() < w * h * 4 {
        return None;
    }
    let (ow, oh) = (w.div_ceil(sample), h.div_ceil(sample));
    let mut out = vec![0u8; ow * oh * 4];
    for oy in 0..oh {
        for ox in 0..ow {
            let (mut r, mut g, mut b, mut a, mut n) = (0u64, 0u64, 0u64, 0u64, 0u64);
            for y in oy * sample..h.min((oy + 1) * sample) {
                for x in ox * sample..w.min((ox + 1) * sample) {
                    let p = &input[(y * w + x) * 4..(y * w + x) * 4 + 4];
                    let pa = p[3] as u64;
                    r += p[0] as u64 * pa;
                    g += p[1] as u64 * pa;
                    b += p[2] as u64 * pa;
                    a += pa;
                    n += 1;
                }
            }
            let q = &mut out[(oy * ow + ox) * 4..(oy * ow + ox) * 4 + 4];
            // (No alpha at all: no color.)
            let color = |c: u64| (c + a / 2).checked_div(a).unwrap_or(0) as u8;
            q[0] = color(r);
            q[1] = color(g);
            q[2] = color(b);
            q[3] = ((a + n / 2) / n) as u8;
        }
    }
    Some((ow, oh, out))
}

// ---- Decoded rows scaled down as they come ----------------------------------------------------------------------

/// Where a decoder that makes its pixels a row (or a part of one) at a time puts them, `width` x `height` straight
/// RGBA in all, to come out 1/`sample` the size as [`scale_down_rgba`] makes it, to the bit: a whole image is never
/// held, only the output and, while a band of `sample` rows is under way, a sum for each of its columns. Rows in
/// order ([`row`](Shrink::row)), or in any order, as an interlaced PNG's passes bring them ([`scattered`](Shrink::scattered):
/// a sum for each output pixel then). Or a part of the rows in order ([`part`](Shrink::part)), the parts' outputs
/// put together after ([`join`](Shrink::join)): for a decoder whose threads each make the rows of a band of the
/// picture.
pub(super) struct Shrink {
    width: usize,
    height: usize,
    sample: usize,
    out_width: usize,
    out_height: usize,
    /// The output rows from `out_first` on that its rows make all of (all of them, but for a part).
    out: Vec<u8>,
    out_first: usize,
    /// Per output column of the band under way (rows in order), or per output pixel (scattered): its color sums
    /// weighted by alpha, then its alpha's.
    sums: Sums,
    scattered: bool,
    /// The rows it is given (rows in order): all of them, or a part's.
    rows: std::ops::Range<usize>,
    /// The next row expected (rows in order).
    next: usize,
    /// A part's output rows that other parts' rows go into too (its first and last, where it starts or ends inside
    /// one): which, and the sums of its rows' pixels in them (four for each output pixel), wide.
    edges: Vec<(usize, Vec<u64>)>,
}

/// Sums of a pixel's channels: 32 bits each while they can't overflow (a box of up to 256 x 256 pixels), else 64.
enum Sums {
    None,
    Narrow(Vec<u32>),
    Wide(Vec<u64>),
}

impl Sums {
    fn new(n: usize, sample: usize) -> Option<Sums> {
        let mut v = Vec::new();
        Some(if sample <= 1 {
            Sums::None
        } else if sample <= 256 {
            v.try_reserve_exact(n * 4).ok()?;
            v.resize(n * 4, 0u32);
            Sums::Narrow(v)
        } else {
            let mut w = Vec::new();
            w.try_reserve_exact(n * 4).ok()?;
            w.resize(n * 4, 0u64);
            Sums::Wide(w)
        })
    }

    #[inline]
    fn add(&mut self, i: usize, p: &[u8]) {
        let a = p[3] as u32;
        match self {
            Sums::Narrow(s) => {
                let s = &mut s[i * 4..i * 4 + 4];
                s[0] += p[0] as u32 * a;
                s[1] += p[1] as u32 * a;
                s[2] += p[2] as u32 * a;
                s[3] += a;
            }
            Sums::Wide(s) => {
                let s = &mut s[i * 4..i * 4 + 4];
                s[0] += (p[0] as u32 * a) as u64;
                s[1] += (p[1] as u32 * a) as u64;
                s[2] += (p[2] as u32 * a) as u64;
                s[3] += a as u64;
            }
            Sums::None => {}
        }
    }

    /// A run of `pixels` from column `x` of a row added to the sums of output pixels `base`, `base + 1`, … (each of
    /// `s` columns).
    fn add_row(&mut self, base: usize, x: usize, pixels: &[u8], s: usize) {
        match self {
            Sums::Narrow(v) => add_row_in(v, base, x, pixels, s),
            Sums::Wide(v) => add_row_in(v, base, x, pixels, s),
            Sums::None => {}
        }
    }

    /// Pixel `i`'s average of `n` pixels as [`scale_down_rgba`] makes it; its sums back to 0.
    #[inline]
    fn take(&mut self, i: usize, n: u64, q: &mut [u8]) {
        let mut s = [0u64; 4];
        match self {
            Sums::Narrow(v) => {
                for (d, c) in s.iter_mut().zip(&mut v[i * 4..i * 4 + 4]) {
                    *d = std::mem::take(c) as u64;
                }
            }
            Sums::Wide(v) => {
                for (d, c) in s.iter_mut().zip(&mut v[i * 4..i * 4 + 4]) {
                    *d = std::mem::take(c);
                }
            }
            Sums::None => return,
        }
        average(s, n, q);
    }

    /// The sums of pixels `0..n` (four each), wide; they back to 0.
    fn drain(&mut self, n: usize) -> Vec<u64> {
        match self {
            Sums::Narrow(v) => v[..n * 4].iter_mut().map(|c| std::mem::take(c) as u64).collect(),
            Sums::Wide(v) => v[..n * 4].iter_mut().map(std::mem::take).collect(),
            Sums::None => Vec::new(),
        }
    }
}

/// The average of `n` pixels whose color sums weighted by alpha, then alpha's, are `s`, as [`scale_down_rgba`] makes
/// it.
#[inline]
fn average(s: [u64; 4], n: u64, q: &mut [u8]) {
    let a = s[3];
    // (No alpha at all: no color.)
    let color = |c: u64| (c + a / 2).checked_div(a).unwrap_or(0) as u8;
    q[0] = color(s[0]);
    q[1] = color(s[1]);
    q[2] = color(s[2]);
    q[3] = ((a + n / 2) / n) as u8;
}

/// [`Sums::add_row`] of sums of one width.
fn add_row_in<T: Copy + std::ops::AddAssign + From<u32>>(
    sums: &mut [T],
    base: usize,
    x: usize,
    pixels: &[u8],
    s: usize,
) {
    let (mut column, mut left) = (base + x / s, s - x % s);
    for p in pixels.as_chunks::<4>().0 {
        let a = p[3] as u32;
        let q = &mut sums[column * 4..column * 4 + 4];
        q[0] += T::from(p[0] as u32 * a);
        q[1] += T::from(p[1] as u32 * a);
        q[2] += T::from(p[2] as u32 * a);
        q[3] += T::from(a);
        left -= 1;
        if left == 0 {
            column += 1;
            left = s;
        }
    }
}

impl Shrink {
    /// For rows in order; none if the output can't be allocated (or a side is 0).
    pub(super) fn new(width: usize, height: usize, sample: usize) -> Option<Shrink> {
        Shrink::make(width, height, sample, false, 0..height)
    }

    /// For pixels in any order (each given once).
    pub(super) fn scattered(width: usize, height: usize, sample: usize) -> Option<Shrink> {
        Shrink::make(width, height, sample, true, 0..height)
    }

    /// For rows `rows` of the picture, in order (a band of it, the others' given to other parts): what they make of
    /// the output, to be [`join`](Shrink::join)ed with the others'.
    pub(super) fn part(width: usize, height: usize, sample: usize, rows: std::ops::Range<usize>) -> Option<Shrink> {
        Shrink::make(width, height, sample, false, rows.start.min(height)..rows.end.min(height))
    }

    fn make(
        width: usize,
        height: usize,
        sample: usize,
        scattered: bool,
        rows: std::ops::Range<usize>,
    ) -> Option<Shrink> {
        let sample = sample.max(1);
        if width == 0 || height == 0 {
            return None;
        }
        let (out_width, out_height) = (width.div_ceil(sample), height.div_ceil(sample));
        // The output rows these rows make all of: from the first that starts with them to the last that ends in them.
        let out_first = rows.start.div_ceil(sample);
        let out_end = if rows.end >= height { out_height } else { rows.end / sample };
        let n = out_width.checked_mul(out_end.saturating_sub(out_first))?.checked_mul(4)?;
        let mut out = Vec::new();
        out.try_reserve_exact(n).ok()?;
        out.resize(n, 0);
        let sums = Sums::new(if scattered { out_width * out_height } else { out_width }, sample)?;
        let next = rows.start;
        Some(Shrink {
            width,
            height,
            sample,
            out_width,
            out_height,
            out,
            out_first,
            sums,
            scattered,
            rows,
            next,
            edges: Vec::new(),
        })
    }

    /// How many pixels output pixel (`ox`, `oy`) covers.
    fn covered(&self, ox: usize, oy: usize) -> u64 {
        covered(self.width, self.height, self.sample, ox, oy)
    }

    /// The next row (rows come in order) of `width` pixels, or of `pixels.len() / 4` from column `x`: a row may come
    /// in parts, left to right, the row done with its last pixel.
    pub(super) fn row_part(&mut self, x: usize, pixels: &[u8]) {
        debug_assert!(!self.scattered);
        let y = self.next;
        if y >= self.rows.end {
            return;
        }
        let n = (pixels.len() / 4).min(self.width.saturating_sub(x));
        let s = self.sample;
        if s == 1 {
            let at = ((y - self.out_first) * self.width + x) * 4;
            self.out[at..at + n * 4].copy_from_slice(&pixels[..n * 4]);
        } else {
            self.sums.add_row(0, x, &pixels[..n * 4], s);
        }
        if x + n < self.width {
            return;
        }
        self.next += 1;
        // The band's last row (or the part's): its output row, or what this part has of it.
        if s > 1 && (self.next.is_multiple_of(s) || self.next == self.rows.end) {
            let oy = y / s;
            let whole = oy * s >= self.rows.start && self.height.min((oy + 1) * s) <= self.rows.end;
            if whole {
                for ox in 0..self.out_width {
                    let n = self.covered(ox, oy);
                    let at = ((oy - self.out_first) * self.out_width + ox) * 4;
                    self.sums.take(ox, n, &mut self.out[at..at + 4]);
                }
            } else {
                let sums = self.sums.drain(self.out_width);
                self.edges.push((oy, sums));
            }
        }
    }

    /// The next row, whole.
    pub(super) fn row(&mut self, pixels: &[u8]) {
        self.row_part(0, pixels);
    }

    /// Pixel (`x`, `y`) given out of order.
    #[inline]
    pub(super) fn pixel(&mut self, x: usize, y: usize, p: &[u8]) {
        debug_assert!(self.scattered);
        if x >= self.width || y >= self.height {
            return;
        }
        let s = self.sample;
        if s == 1 {
            let at = (y * self.width + x) * 4;
            self.out[at..at + 4].copy_from_slice(&p[..4]);
        } else {
            self.sums.add((y / s) * self.out_width + x / s, p);
        }
    }

    /// Whether every row came (in order; a part's rows).
    pub(super) fn complete(&self) -> bool {
        self.scattered || self.next >= self.rows.end
    }

    /// The output (rows still to come: none, the picture cut short). Of all the rows: a part's are
    /// [`join`](Shrink::join)ed.
    pub(super) fn finish(mut self) -> Option<super::codec::RgbaImage> {
        if !self.complete() || self.rows != (0..self.height) {
            return None;
        }
        if self.scattered && self.sample > 1 {
            for oy in 0..self.out_height {
                for ox in 0..self.out_width {
                    let n = self.covered(ox, oy);
                    let i = oy * self.out_width + ox;
                    self.sums.take(i, n, &mut self.out[i * 4..i * 4 + 4]);
                }
            }
        }
        Some(super::codec::RgbaImage { width: self.out_width as i32, height: self.out_height as i32, rgba: self.out })
    }

    /// The output of parts that between them had every row once, in order: what one [`Shrink`] given all the rows
    /// makes, to the bit (the output rows parts share summed from each one's sums). None where a part is missing,
    /// not complete, or of another picture.
    pub(super) fn join(parts: Vec<Shrink>) -> Option<super::codec::RgbaImage> {
        let first = parts.first()?;
        let (width, height, sample) = (first.width, first.height, first.sample);
        let (out_width, out_height) = (first.out_width, first.out_height);
        let mut at = 0;
        for part in &parts {
            let same = (part.width, part.height, part.sample) == (width, height, sample);
            if !same || part.scattered || !part.complete() || part.rows.start != at {
                return None;
            }
            at = part.rows.end;
        }
        if at != height {
            return None;
        }
        if parts.len() == 1 {
            return parts.into_iter().next()?.finish();
        }
        let mut out = Vec::new();
        out.try_reserve_exact(out_width * out_height * 4).ok()?;
        out.resize(out_width * out_height * 4, 0);
        // Shared rows' sums, by row (each in a few parts next to each other).
        let mut shared: Vec<(usize, Vec<u64>)> = Vec::new();
        for part in parts {
            let start = part.out_first * out_width * 4;
            out[start..start + part.out.len()].copy_from_slice(&part.out);
            for (oy, sums) in part.edges {
                match shared.iter_mut().rev().find(|(row, _)| *row == oy) {
                    Some((_, total)) => total.iter_mut().zip(sums).for_each(|(t, s)| *t += s),
                    None => shared.push((oy, sums)),
                }
            }
        }
        for (oy, sums) in shared {
            for (ox, s) in sums.as_chunks::<4>().0.iter().enumerate() {
                let n = covered(width, height, sample, ox, oy);
                let at = (oy * out_width + ox) * 4;
                average(*s, n, &mut out[at..at + 4]);
            }
        }
        Some(super::codec::RgbaImage { width: out_width as i32, height: out_height as i32, rgba: out })
    }
}

/// How many pixels of a `width` x `height` picture output pixel (`ox`, `oy`) of its 1/`sample` covers.
fn covered(width: usize, height: usize, sample: usize, ox: usize, oy: usize) -> u64 {
    let rows = height.min((oy + 1) * sample) - oy * sample;
    let columns = width.min((ox + 1) * sample) - ox * sample;
    (rows * columns) as u64
}

// ---- An exact size --------------------------------------------------------------------------------------------------

/// Which input pixels (from `.0`) make an output one along an axis of `n_in` made `n_out`, and how much each: down,
/// how much of each the output pixel covers (an area average); up, the two nearest its center (bilinear), as
/// Android's `inScaled` filter does.
fn taps(n_in: usize, n_out: usize) -> Vec<(usize, Vec<f32>)> {
    let ratio = n_in as f64 / n_out as f64;
    (0..n_out)
        .map(|i| {
            if n_out <= n_in {
                let (from, to) = (i as f64 * ratio, (i + 1) as f64 * ratio);
                let first = from.floor() as usize;
                let last = (to.ceil() as usize).min(n_in);
                let weights =
                    (first..last).map(|j| ((to.min(j as f64 + 1.0) - from.max(j as f64)).max(0.0)) as f32).collect();
                (first, weights)
            } else {
                let center = ((i as f64 + 0.5) * ratio - 0.5).clamp(0.0, (n_in - 1) as f64);
                let first = (center.floor() as usize).min(n_in - 1);
                let f = (center - first as f64) as f32;
                if first + 1 < n_in { (first, vec![1.0 - f, f]) } else { (first, vec![1.0]) }
            }
        })
        .collect()
}

/// `w` x `h` straight RGBA pixels resampled to exactly `ow` x `oh` (a Coil request's `Precision.EXACT`): an area
/// average down, bilinear up, each axis by itself; colors weighted by alpha (a transparent pixel adds none), in the
/// values the pixels have (the same as [`scale_down`]'s). None for an empty size or too few pixels.
pub(super) fn resize_rgba(w: usize, h: usize, input: &[u8], ow: usize, oh: usize) -> Option<Vec<u8>> {
    if w == 0 || h == 0 || ow == 0 || oh == 0 || input.len() < w * h * 4 {
        return None;
    }
    if (w, h) == (ow, oh) {
        return Some(input[..w * h * 4].to_vec());
    }
    let (across, down) = (taps(w, ow), taps(h, oh));
    // Across first, alpha-weighted (premultiplied) sums each output column of each input row, made a weighted mean.
    let mut middle = vec![0f32; ow * h * 4];
    for y in 0..h {
        let row = &input[y * w * 4..(y + 1) * w * 4];
        for (ox, (first, weights)) in across.iter().enumerate() {
            let (mut sum, mut total) = ([0f32; 4], 0f32);
            for (k, wt) in weights.iter().enumerate() {
                let p = &row[(first + k) * 4..(first + k) * 4 + 4];
                let a = p[3] as f32 * wt;
                sum[0] += p[0] as f32 * a;
                sum[1] += p[1] as f32 * a;
                sum[2] += p[2] as f32 * a;
                sum[3] += a;
                total += wt;
            }
            let m = &mut middle[(y * ow + ox) * 4..(y * ow + ox) * 4 + 4];
            for (m, s) in m.iter_mut().zip(sum) {
                *m = if total > 0.0 { s / total } else { 0.0 };
            }
        }
    }
    let mut out = vec![0u8; ow * oh * 4];
    for (oy, (first, weights)) in down.iter().enumerate() {
        for ox in 0..ow {
            let (mut sum, mut total) = ([0f32; 4], 0f32);
            for (k, wt) in weights.iter().enumerate() {
                let m = &middle[((first + k) * ow + ox) * 4..((first + k) * ow + ox) * 4 + 4];
                for (s, m) in sum.iter_mut().zip(m) {
                    *s += m * wt;
                }
                total += wt;
            }
            let a = if total > 0.0 { sum[3] / total } else { 0.0 };
            let q = &mut out[(oy * ow + ox) * 4..(oy * ow + ox) * 4 + 4];
            for c in 0..3 {
                // (No alpha at all: no color.)
                q[c] = if sum[3] > 0.0 { (sum[c] / sum[3]).round().clamp(0.0, 255.0) as u8 } else { 0 };
            }
            q[3] = a.round().clamp(0.0, 255.0) as u8;
        }
    }
    Some(out)
}

/// A bitmap resampled to exactly `width` x `height` as [`resize_rgba`] does, in the colors it is in; itself where it
/// is that size already (or can't be).
pub fn resize_exact(image: &ImageBitmap, width: i32, height: i32) -> ImageBitmap {
    if width <= 0 || height <= 0 || (image.width(), image.height()) == (width, height) {
        return image.clone();
    }
    let (pixels, colors) = match image.cpu_copy() {
        (_, rgba, _, Some(colors)) => (rgba, Some(colors)),
        _ => (image.pixels(), None),
    };
    let (w, h) = (image.width() as usize, image.height() as usize);
    resize_rgba(w, h, &pixels, width as usize, height as usize)
        .and_then(|out| ImageBitmap::from_pixels_in(width, height, out, colors))
        .inspect(|resized| resized.set_gainmap(image.gainmap()))
        .inspect(|resized| resized.set_animation(image.animation().map(|a| a.resized(width, height))))
        .unwrap_or_else(|| image.clone())
}
