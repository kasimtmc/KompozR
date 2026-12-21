//! KompozR's XML reader (resources' vector drawables and animated vectors, strings files, SVG): any bytes are a
//! document or an error, never a panic.
#![no_main]

use kompoz_resources::vector::xmldom::parse_xml_bytes;
use libfuzzer_sys::fuzz_target;

fuzz_target!(|data: &[u8]| {
    let _ = parse_xml_bytes(data);
});
