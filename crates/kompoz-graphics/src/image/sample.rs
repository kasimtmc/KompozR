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
/// decoded (smaller inverse DCTs, as libjpeg's `scale_denom` and Android's `inSampleSize`), rather than decoded whole
/// and averaged: several times as fast and with a fraction of the memory, to the same size, the pixels a little
/// different.
///
/// `allow_hdr` (false by default): an Ultra HDR JPEG keeps its gain map ([`ImageBitmap::gainmap`]), and is drawn brighter
/// than SDR white where the display shows that.
///
/// `allow_animation` (false by default): an animated GIF or WebP keeps its other frames too
/// ([`ImageBitmap::animation`]), as its file.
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
