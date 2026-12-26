//! Bitmaps (Compose's ImageBitmap) and the pixels read from them (PixelMap), how an image is scaled into a space
//! (ContentScale, ScaleFactor), image files decoded (JPEG, PNG, WebP, GIF, BMP) at the size they are wanted at or whole,
//! PNG and JPEG written, and EXIF metadata read and carried over. A picture keeps its own colours (its ICC profile,
//! PNG's colour chunks: [`read_icc_profile`], [`ImageBitmap::from_pixels_with_icc_profile`]), an Ultra HDR JPEG its
//! gain map ([`Gainmap`](struct@Gainmap), written back by [`JpegOptions`](struct@JpegOptions)), an animated GIF or
//! WebP its frames ([`ImageAnimation`]).

mod animation;
mod bitmap;
mod bmp_decoder;
mod bounds;
mod codec;
mod colors;
mod content_scale;
mod exif;
mod gainmap;
mod gif;
mod heif;
mod icc;
mod jpeg;
mod jpeg_encoder;
mod png_decoder;
mod sample;
mod webp;

pub use animation::{ImageAnimation, ImageAnimationFrames};
pub use bitmap::{ImageBitmap, ImageBitmapConfig, PixelMap, PixelWriter, WeakImageBitmap, set_bitmap_read_back};
pub use bmp_decoder::decode_bmp;
pub use bounds::{
    ImageBounds, ImageFileOpener, SeekRead, decode_image_bounds, image_size, image_size_of_bytes, image_size_of_reader,
    set_image_bounds_fallback, set_image_file_opener,
};
pub use codec::{
    CompressFormat, RgbaImage, decode_exact_size, decode_image, decode_image_oriented, decode_to_image_bitmap,
    encode_png, save_png,
};
#[doc(hidden)]
pub use colors::ImageColors;
#[doc(hidden)]
pub use colors::hdr_picture_pixel;
pub use content_scale::{ComputeScaleFactor, ContentScale, ScaleFactor, lerp_scale_factor};
pub use exif::{
    ExifOrientation, ExifOrientationPolicy, apply_exif_orientation, exif_orientation, exif_with_orientation,
    heif_transformation, read_exif,
};
pub use gainmap::{Gainmap, GainmapPrimaries, decode_gainmap};
pub use heif::{HeifThumbnail, heif_thumbnail};
pub use icc::read_icc_profile;
pub use jpeg_encoder::{ChromaSubsampling, JpegOptions, encode_jpeg, encode_jpeg_with, save_jpeg};
pub use png_decoder::decode_png;
pub use sample::{
    ImageRequestSize, MAX_BITMAP_DIMENSION, MAX_BITMAP_PIXELS, MAX_IMAGE_DIMENSION, exact_image_size, image_covers,
    image_sample_size, resize_exact, scale_down,
};
