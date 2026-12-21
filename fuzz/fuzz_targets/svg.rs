//! SVG files (a resource's, a downloaded icon): any bytes are a painter or an error, never a panic.
#![no_main]

use kompoz_graphics::Density;
use kompoz_resources::svg::SvgPainter;
use libfuzzer_sys::fuzz_target;

fuzz_target!(|data: &[u8]| {
    let _ = SvgPainter::decode(data, Density { density: 2.0, font_scale: 1.0 });
});
