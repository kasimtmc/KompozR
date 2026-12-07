//! Image files decoded into bitmaps (JPEG, PNG, WebP, BMP), scaled down for the size they are wanted at (or whole),
//! and PNG and JPEG written. Pure Rust everywhere: the `png`, `zune-jpeg` and `image-webp` crates, BMP read and JPEG
//! written here (where the C++ Kompoz used each platform's decoders: BitmapFactory, WIC, the browser, libpng,
//! libjpeg-turbo, libwebp).

use super::bitmap::ImageBitmap;
use super::exif::{ExifOrientationPolicy, apply_exif_orientation, exif_orientation};
use super::jpeg_encoder::{JpegOptions, encode_jpeg, encode_jpeg_with};
use super::sample::{ImageRequestSize, image_sample_size, scale_down_rgba};
use std::io::Cursor;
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

/// An image file's bytes decoded (JPEG, PNG, WebP, BMP, by what the bytes are), scaled down for `size` as
/// [`image_sample_size`] says (by averaging, as [`scale_down`](super::scale_down) does); none if they can't be.
/// Straight RGBA in sRGB: a PNG's gAMA chunk honored, as libpng's simplified API does (else sRGB; no ICC profile
/// or chromaticities read, as libpng's, libjpeg-turbo's and libwebp's weren't), no EXIF orientation applied (as
/// BitmapFactory and libjpeg-turbo don't); an animated PNG's or WebP's first frame.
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
    let image = decode_rgba(bytes)?;
    let orientation = exif_orientation(bytes, policy);
    let (w, h) = orientation.shown_size(image.width, image.height);
    let sample = image_sample_size(w, h, size);
    apply_exif_orientation(image.scaled_down(sample), orientation).into_bitmap()
}

/// An image file's bytes decoded whole, as stored.
fn decode_rgba(bytes: &[u8]) -> Option<RgbaImage> {
    if bytes.len() < 12 {
        return None;
    }
    if bytes[..3] == [0xFF, 0xD8, 0xFF] {
        decode_jpeg(bytes)
    } else if &bytes[..4] == b"RIFF" && &bytes[8..12] == b"WEBP" {
        decode_webp(bytes)
    } else if bytes.starts_with(PNG_SIGNATURE) {
        super::png_decoder::decode_png(bytes)
    } else if bytes.starts_with(b"BM") {
        super::bmp_decoder::decode_bmp(bytes)
    } else {
        None
    }
}

/// An image file's bytes decoded whole (Compose's ByteArray.decodeToImageBitmap; where it throws, none).
pub fn decode_to_image_bitmap(bytes: &[u8]) -> Option<ImageBitmap> {
    decode_image(bytes, ImageRequestSize::default())
}

pub(super) const PNG_SIGNATURE: &[u8] = b"\x89PNG\r\n\x1a\n";

/// A JPEG (baseline or progressive; gray, YCbCr, RGB, CMYK or YCCK) as RGBA.
fn decode_jpeg(bytes: &[u8]) -> Option<RgbaImage> {
    use zune_jpeg::JpegDecoder;
    use zune_jpeg::zune_core::bytestream::ZCursor;
    use zune_jpeg::zune_core::colorspace::ColorSpace;
    use zune_jpeg::zune_core::options::DecoderOptions;
    guarded(|| {
        // (RGB, made RGBA here: zune-jpeg 0.5 writes a CMYK one's RGBA 3 bytes a pixel.)
        let options = DecoderOptions::default()
            .jpeg_set_out_colorspace(ColorSpace::RGB)
            .set_max_width(32768)
            .set_max_height(32768);
        let mut decoder = JpegDecoder::new_with_options(ZCursor::new(bytes), options);
        decoder.decode_headers().ok()?;
        let info = decoder.info()?;
        let (w, h) = (info.width as u64, info.height as u64);
        if !size_ok(w, h) || decoder.output_colorspace()? != ColorSpace::RGB {
            return None;
        }
        // Decoded into the RGBA buffer's first three quarters, then spread out in place from the end (a photo's
        // hundreds of MB: no second buffer).
        let n = (w * h) as usize;
        let size = decoder.output_buffer_size()?;
        if size < n * 3 {
            return None;
        }
        let mut rgba = vec![0u8; size.max(n * 4)];
        decoder.decode_into(&mut rgba[..size]).ok()?;
        rgba.truncate(n * 4);
        for i in (0..n).rev() {
            let (r, g, b) = (rgba[i * 3], rgba[i * 3 + 1], rgba[i * 3 + 2]);
            rgba[i * 4..i * 4 + 4].copy_from_slice(&[r, g, b, 255]);
        }
        Some(RgbaImage { width: w as i32, height: h as i32, rgba })
    })
}

/// A WebP (lossy, lossless, with alpha; an animated one's first frame, over transparent) as RGBA.
fn decode_webp(bytes: &[u8]) -> Option<RgbaImage> {
    use image_webp::WebPDecoder;
    guarded(|| {
        let mut decoder = WebPDecoder::new(Cursor::new(bytes)).ok()?;
        let (w, h) = decoder.dimensions();
        if !size_ok(w as u64, h as u64) {
            return None;
        }
        let n = w as usize * h as usize;
        let size = decoder.output_buffer_size()?;
        let alpha = decoder.has_alpha();
        if size != if alpha { n * 4 } else { n * 3 } {
            return None;
        }
        // (Without alpha: RGB into the buffer's first three quarters, spread out in place from the end.)
        let mut rgba = vec![0u8; n * 4];
        decoder.read_image(&mut rgba[..size]).ok()?;
        if !alpha {
            for i in (0..n).rev() {
                let (r, g, b) = (rgba[i * 3], rgba[i * 3 + 1], rgba[i * 3 + 2]);
                rgba[i * 4..i * 4 + 4].copy_from_slice(&[r, g, b, 255]);
            }
        }
        Some(RgbaImage { width: w as i32, height: h as i32, rgba })
    })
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
/// Kotlin: `CompressFormat.JPEG`, `CompressFormat.PNG`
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

    /// Its pixels as a JPEG file's bytes written as `options` say (4:4:4, an EXIF block: see
    /// [`encode_jpeg_with`]); none if they can't be.
    pub fn encode_jpeg(&self, options: &JpegOptions) -> Option<Vec<u8>> {
        encode_jpeg_with(self.width(), self.height(), &self.pixels(), options)
    }
}

/// The same written to `path`.
pub fn save_png(path: impl AsRef<std::path::Path>, width: i32, height: i32, rgba: &[u8]) -> std::io::Result<()> {
    let bytes = encode_png(width, height, rgba)
        .ok_or_else(|| std::io::Error::new(std::io::ErrorKind::InvalidInput, "no pixels to write"))?;
    std::fs::write(path, bytes)
}
