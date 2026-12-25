//! Image files decoded into bitmaps (JPEG, PNG, WebP, GIF, BMP), scaled down for the size they are wanted at (or
//! whole), and PNG and JPEG written. Pure Rust everywhere: the `png` crate, WebP (image-webp's decoders, a row at a
//! time), JPEG read and written, GIF, BMP and WebP's animations read here (not each platform's decoders: BitmapFactory,
//! WIC, the browser, libpng, libjpeg-turbo, libwebp).

use super::animation::{ImageAnimation, decode_first_frame};
use super::bitmap::ImageBitmap;
use super::colors::{Conversion, FileColors, ImageColors};
use super::exif::{ExifOrientationPolicy, apply_exif_orientation, exif_orientation};
use super::gainmap::{FoundGainmap, GainmapPrimaries};
use super::gif::is_gif;
use super::icc::{jpeg_colors, profile_colors, webp_colors};
use super::jpeg_encoder::{JpegOptions, encode_jpeg, encode_jpeg_with};
use super::sample::{ImageRequestSize, Shrink, exact_image_size, image_sample_size, resize_exact, scale_down_rgba};
use std::panic::{AssertUnwindSafe, catch_unwind};

/// Pixels as straight RGBA bytes, the top row first.
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct RgbaImage {
    pub width: i32,
    pub height: i32,
    pub rgba: Vec<u8>,
}

impl RgbaImage {
    /// As a bitmap (Argb8888, sRGB).
    pub fn into_bitmap(self) -> Option<ImageBitmap> {
        ImageBitmap::from_pixels(self.width, self.height, self.rgba)
    }

    /// As a bitmap whose pixels are in `colors` (none: sRGB).
    pub(super) fn into_bitmap_in(self, colors: Option<ImageColors>) -> Option<ImageBitmap> {
        ImageBitmap::from_pixels_in(self.width, self.height, self.rgba, colors)
    }

    /// 1/`sample` the size, as [`scale_down`](super::scale_down) makes it (a sample of 1 or less: as it is).
    pub fn scaled_down(self, sample: i32) -> RgbaImage {
        if sample <= 1 {
            return self;
        }
        match scale_down_rgba(self.width as usize, self.height as usize, &self.rgba, sample as usize) {
            Some((w, h, rgba)) => RgbaImage { width: w as i32, height: h as i32, rgba },
            None => self,
        }
    }
}

/// What is decoded at most: what a bitmap can be ([`MAX_BITMAP_DIMENSION`](super::MAX_BITMAP_DIMENSION) each way,
/// [`MAX_BITMAP_PIXELS`](super::MAX_BITMAP_PIXELS) in all), a request for the image at its full size
/// ([`ImageRequestSize::original`]) getting all of it; others are scaled down after (to
/// [`MAX_IMAGE_DIMENSION`](super::MAX_IMAGE_DIMENSION) by default).
pub(super) fn size_ok(width: u64, height: u64) -> bool {
    width <= i32::MAX as u64 && height <= i32::MAX as u64 && ImageBitmap::size_ok(width as i32, height as i32)
}

/// `decode` run where a decoder of malformed bytes may panic: none then.
pub(super) fn guarded<T>(decode: impl FnOnce() -> Option<T>) -> Option<T> {
    catch_unwind(AssertUnwindSafe(decode)).ok().flatten()
}

/// An image file's bytes decoded (JPEG, PNG, WebP, GIF, BMP, by what the bytes are), scaled down for `size` as
/// [`image_sample_size`] says (by averaging, as [`scale_down`](super::scale_down) does; a JPEG as it is decoded, if
/// `size` says so); none if they can't be.
/// In the colors its file says: a JPEG's, PNG's or WebP's ICC profile (a matrix and curves: Display P3, Adobe RGB,
/// ProPhoto RGB and the like, or gray's curve), a PNG's cICP, sRGB, gAMA and cHRM chunks by the PNG specification's
/// order; sRGB where it says nothing, or nothing that can be read (a profile of tables alone, of CMYK, a broken one).
/// Colors outside sRGB are kept, and drawn where a window shows them; [`ImageBitmap::pixels`] and what reads through
/// it gives sRGB, and [`ImageBitmap::color_space`] the file's. An Ultra HDR JPEG's gain map comes with it
/// ([`ImageBitmap::gainmap`]) where `size` allows HDR. A PNG's HDR (PQ, HLG) is tone mapped to sRGB. No EXIF
/// orientation applied (as BitmapFactory and libjpeg-turbo don't). An animated picture's first frame; a GIF's and a WebP's
/// others come with it ([`ImageBitmap::animation`]) where `size` allows animation.
pub fn decode_image(bytes: &[u8], size: ImageRequestSize) -> Option<ImageBitmap> {
    decode_image_oriented(bytes, size, ExifOrientationPolicy::Ignore)
}

/// An image file's bytes decoded as [`decode_image`] does, then turned and mirrored upright as its EXIF orientation
/// says where `policy` reads it (Coil's `ExifOrientationStrategy`), scaled down for `size` by its upright size.
pub fn decode_image_oriented(
    bytes: &[u8],
    size: ImageRequestSize,
    policy: ExifOrientationPolicy,
) -> Option<ImageBitmap> {
    let orientation = exif_orientation(bytes, policy);
    // (The image's own size as shown, once it is known: what an exact size is worked out from.)
    let shown = std::cell::Cell::new((0, 0));
    let sample_size = |width: i32, height: i32| {
        let (w, h) = orientation.shown_size(width, height);
        shown.set((w, h));
        image_sample_size(w, h, size)
    };
    let mut sampled = 1;
    let (mut image, colors) = if size.jpeg_dct_scaling && is_jpeg(bytes) {
        // To 1/8 at most as it is decoded, then by averaging. (Both round sizes up: the same size as at once.)
        let mut rest = 1;
        let image = guarded(|| {
            super::jpeg::decode_jpeg(bytes, |width, height| {
                let sample = sample_size(width, height);
                sampled = sample;
                rest = (sample / 8).max(1);
                sample.min(8) as usize
            })
        })?;
        (image.scaled_down(rest), jpeg_colors(bytes))
    } else if let Some(decoded) = decode_streamed(bytes, &mut |width, height| {
        sampled = sample_size(width, height);
        sampled
    }) {
        // (PNG, WebP: scaled down as their rows are decoded.)
        decoded?
    } else {
        let (image, colors) = decode_rgba(bytes)?;
        sampled = sample_size(image.width, image.height);
        (image.scaled_down(sampled), colors)
    };
    // (Its curves made sRGB's once it is scaled down: fewer pixels. Nothing for sRGB's own, Display P3's too.)
    let (conversion, colors) = colors.map_or((Conversion::None, None), |c| c.conversion(256));
    conversion.convert(&mut image.rgba);
    let bitmap = apply_exif_orientation(image, orientation).into_bitmap_in(colors)?;
    if size.allow_hdr
        && let Some(found) = FoundGainmap::of(bytes)
        && let Some(contents) = found.decode(sampled)
        && let Some(contents) = apply_exif_orientation(contents, orientation).into_bitmap()
    {
        bitmap.set_gainmap(found.gainmap(contents));
    }
    if size.allow_animation && !is_jpeg(bytes) {
        bitmap.set_animation(ImageAnimation::of(bytes, sampled, orientation));
    }
    Some(decode_exact_size(bitmap, shown.get(), size))
}

/// A bitmap decoded for `size` (by a power of two, as it is shown) resampled to the exact size it asks for, where it
/// does ([`ImageRequestSize::exact`]): the size [`exact_image_size`] gives for the image's `original` size (as shown);
/// for platform decoders' bitmaps as for KompozR's.
pub fn decode_exact_size(bitmap: ImageBitmap, original: (i32, i32), size: ImageRequestSize) -> ImageBitmap {
    if !size.exact {
        return bitmap;
    }
    match exact_image_size(original.0, original.1, size) {
        Some((w, h)) => resize_exact(&bitmap, w, h),
        None => bitmap,
    }
}

/// A PNG or a WebP decoded and scaled down as its rows come, by what `sample` says for its size (stored, as the
/// file has it); none for other files (outer none), or none for one that can't be decoded (inner).
#[allow(clippy::type_complexity)]
fn decode_streamed(
    bytes: &[u8],
    sample: &mut dyn FnMut(i32, i32) -> i32,
) -> Option<Option<(RgbaImage, Option<FileColors>)>> {
    if bytes.starts_with(PNG_SIGNATURE) {
        Some(super::png_decoder::decode_sampled(bytes, sample))
    } else if bytes.len() >= 12 && &bytes[..4] == b"RIFF" && &bytes[8..12] == b"WEBP" {
        Some(decode_webp_sampled(bytes, sample).map(|image| (image, webp_colors(bytes))))
    } else {
        None
    }
}

pub(super) fn is_jpeg(bytes: &[u8]) -> bool {
    bytes.len() >= 12 && bytes.starts_with(&[0xFF, 0xD8, 0xFF])
}

/// An image file's bytes decoded whole, as stored, and what the file says its samples are (none: sRGB).
fn decode_rgba(bytes: &[u8]) -> Option<(RgbaImage, Option<FileColors>)> {
    if bytes.len() < 12 {
        return None;
    }
    if is_jpeg(bytes) {
        guarded(|| super::jpeg::decode_jpeg(bytes, |_, _| 1)).map(|image| (image, jpeg_colors(bytes)))
    } else if &bytes[..4] == b"RIFF" && &bytes[8..12] == b"WEBP" {
        decode_first_frame(bytes).or_else(|| decode_webp(bytes, None)).map(|image| (image, webp_colors(bytes)))
    } else if is_gif(bytes) {
        decode_first_frame(bytes).map(|image| (image, None))
    } else if bytes.starts_with(PNG_SIGNATURE) {
        super::png_decoder::decode(bytes)
    } else if bytes.starts_with(b"BM") {
        super::bmp_decoder::decode_bmp(bytes).map(|image| (image, None))
    } else {
        None
    }
}

/// An image file's bytes decoded whole (Compose's ByteArray.decodeToImageBitmap; where it throws, none).
pub fn decode_to_image_bitmap(bytes: &[u8]) -> Option<ImageBitmap> {
    decode_image(bytes, ImageRequestSize::default())
}

pub(super) const PNG_SIGNATURE: &[u8] = b"\x89PNG\r\n\x1a\n";

/// A WebP (lossy, lossless, with alpha; an animated one's first frame is [`decode_first_frame`]'s) as RGBA; none if
/// it isn't `expected` big, where that is said.
pub(super) fn decode_webp(bytes: &[u8], expected: Option<(u32, u32)>) -> Option<RgbaImage> {
    let picture = super::webp::Picture::of_file(bytes)?;
    let (w, h) = (picture.width, picture.height);
    if !size_ok(w as u64, h as u64) || expected.is_some_and(|size| size != (w as u32, h as u32)) {
        return None;
    }
    let mut out = Shrink::new(w, h, 1)?;
    guarded(|| picture.decode_rows(&mut |_, row| out.row(row)))?;
    out.finish()
}

/// A still WebP decoded 1/`sample` the size (asked of its width and height) as its rows come: as [`decode_webp`]
/// then [`scale_down`](super::scale_down) make it, to the bit. An animated one's first frame the same way.
fn decode_webp_sampled(bytes: &[u8], sample: &mut dyn FnMut(i32, i32) -> i32) -> Option<RgbaImage> {
    let Some(picture) = super::webp::Picture::of_file(bytes) else {
        return super::animation::webp_first_frame_sampled(bytes, sample);
    };
    let (w, h) = (picture.width, picture.height);
    if !size_ok(w as u64, h as u64) {
        return None;
    }
    let mut out = Shrink::new(w, h, sample(w as i32, h as i32).max(1) as usize)?;
    guarded(|| picture.decode_rows(&mut |_, row| out.row(row)))?;
    out.finish()
}

/// Straight RGBA pixels (`width` x `height`, the top row first) as a PNG file's bytes; none for a size of 0 or too
/// few pixels.
pub fn encode_png(width: i32, height: i32, rgba: &[u8]) -> Option<Vec<u8>> {
    if width <= 0 || height <= 0 || rgba.len() < width as usize * height as usize * 4 {
        return None;
    }
    let mut out = Vec::new();
    let mut encoder = png::Encoder::new(&mut out, width as u32, height as u32);
    encoder.set_color(png::ColorType::Rgba);
    encoder.set_depth(png::BitDepth::Eight);
    let mut writer = encoder.write_header().ok()?;
    writer.write_image_data(&rgba[..width as usize * height as usize * 4]).ok()?;
    writer.finish().ok()?;
    Some(out)
}

/// What an image is written as (Android's `Bitmap.CompressFormat`): a JPEG (lossy, no alpha) or a PNG (lossless).
///
/// Kotlin writes its entries `CompressFormat.JPEG` and `CompressFormat.PNG`.
#[allow(non_camel_case_types, clippy::upper_case_acronyms)]
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum CompressFormat {
    JPEG,
    PNG,
}

impl ImageBitmap {
    /// Its pixels written as `format` into `out` (Android's `Bitmap.compress(format, quality, stream)`): a JPEG at
    /// `quality` (1-100; 4:2:0, over black where it isn't opaque, as Android's), a PNG lossless (the quality
    /// unused, as Android's). False if they can't be (nothing written: the stream's error, or too big a JPEG).
    /// Its pixels as [`pixels`](ImageBitmap::pixels) reads them (read back first where a renderer drew them).
    pub fn compress(&self, format: CompressFormat, quality: i32, out: &mut dyn std::io::Write) -> bool {
        self.encode_to_byte_array(format, quality).is_some_and(|bytes| out.write_all(&bytes).is_ok())
    }

    /// The same as a file's bytes (the inverse of Compose's `ByteArray.decodeToImageBitmap`); none if they can't be.
    /// A JPEG with an EXIF block, or 4:4:4: [`encode_jpeg_with`].
    pub fn encode_to_byte_array(&self, format: CompressFormat, quality: i32) -> Option<Vec<u8>> {
        let pixels = self.pixels();
        match format {
            CompressFormat::JPEG => encode_jpeg(self.width(), self.height(), &pixels, quality),
            CompressFormat::PNG => encode_png(self.width(), self.height(), &pixels),
        }
    }

    /// Its pixels as a JPEG file's bytes written as `options` say (4:4:4, an EXIF block, a gain map: see
    /// [`encode_jpeg_with`]); none if they can't be. In sRGB, or, with an ICC profile, in that one's colors, converted
    /// to them where it is in others. A profile that can't be used is taken as sRGB, as when a picture with it is
    /// decoded: the pixels go in with it as they are. An HDR one (PQ, HLG) is left out, the pixels being SDR.
    pub fn encode_jpeg(&self, options: &JpegOptions) -> Option<Vec<u8>> {
        let (w, h, colors) = (self.width(), self.height(), self.colors());
        let said = options.icc_profile.as_ref().and_then(|profile| profile_colors(profile, 3));
        let mut options = options.clone();
        let mut made = None;
        let mut written = None;
        if let Some(said) = said {
            // (A bitmap in colors of its own was never drawn into: its CPU copy is all of it.)
            let pixels = if colors.is_some() { self.cpu_copy().1 } else { self.pixels() };
            let mut pixels = std::sync::Arc::unwrap_or_clone(pixels);
            if said.make_samples(colors, &mut pixels) {
                made = Some(pixels);
                written = said.conversion(256).1;
            } else {
                options.icc_profile = None;
            }
        }
        // A gain map's gains are for the picture's own primaries: said, where those aren't the ones written. (Gains the
        // same for each channel are the same in any.)
        if let Some(map) = &mut options.gainmap
            && map.alternative_image_primaries.is_none()
            && !ImageColors::same(colors, written)
            && map.of_colors()
        {
            map.alternative_image_primaries = Some(GainmapPrimaries::of(colors));
        }
        match made {
            Some(pixels) => encode_jpeg_with(w, h, &pixels, &options),
            None => encode_jpeg_with(w, h, &self.pixels(), &options),
        }
    }
}

/// The same written to `path`.
pub fn save_png(path: impl AsRef<std::path::Path>, width: i32, height: i32, rgba: &[u8]) -> std::io::Result<()> {
    let bytes = encode_png(width, height, rgba)
        .ok_or_else(|| std::io::Error::new(std::io::ErrorKind::InvalidInput, "no pixels to write"))?;
    std::fs::write(path, bytes)
}
