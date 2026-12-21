//! Android vector drawables (a resource's XML, or a library's): any bytes are an image vector or an error, never a
//! panic, and an image vector read makes its paths.
#![no_main]

use kompoz_graphics::Density;
use kompoz_resources::vector::decode_to_image_vector;
use libfuzzer_sys::fuzz_target;

fuzz_target!(|data: &[u8]| {
    let _ = decode_to_image_vector(data, Density { density: 2.0, font_scale: 1.0 });
});
