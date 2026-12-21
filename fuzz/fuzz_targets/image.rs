//! Image files (JPEG, PNG, WebP, GIF, BMP, HEIF's items; their ICC profiles, EXIF, gain maps; a picture loaded from
//! anywhere): any bytes are a bitmap or none, never a panic. Decoded small (scaled down as they are read) so a run
//! stays quick; HDR and animation allowed, so their paths are read too.
#![no_main]

use kompoz_graphics::{ExifOrientationPolicy, ImageRequestSize, decode_image_oriented};
use libfuzzer_sys::fuzz_target;

fuzz_target!(|data: &[u8]| {
    let size = ImageRequestSize { allow_hdr: true, allow_animation: true, ..ImageRequestSize::new(64, 64, false) };
    let _ = decode_image_oriented(data, size, ExifOrientationPolicy::RespectAll);
});
