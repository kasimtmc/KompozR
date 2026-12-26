//! (stage 20) An image file's size read from its header alone (JPEG, PNG, WebP, GIF, BMP, HEIF and AVIF; their EXIF
//! orientation): any bytes are a size or none, never a panic, and the orientation is the one
//! `decode_image_oriented` turns a picture by.
#![no_main]

use kompoz_graphics::{ExifOrientationPolicy, decode_image_bounds, exif_orientation, image_size_of_bytes};
use libfuzzer_sys::fuzz_target;
use std::io::Cursor;

fuzz_target!(|data: &[u8]| {
    for policy in
        [ExifOrientationPolicy::Ignore, ExifOrientationPolicy::RespectPerformant, ExifOrientationPolicy::RespectAll]
    {
        if let Some(bounds) = decode_image_bounds(Cursor::new(data), policy) {
            assert!(bounds.width > 0 && bounds.height > 0);
            assert_eq!(bounds.orientation, exif_orientation(data, policy));
        }
    }
    let _ = image_size_of_bytes(data);
});
