//! SVG path data (a vector drawable's `pathData`, an SVG's `d`, `PathParser`'s strings): read into nodes as Compose
//! reads it, never a panic, and the nodes made into a path (arcs, curves, their bounds).
#![no_main]

use kompoz_graphics::PathParser;
use libfuzzer_sys::fuzz_target;

fuzz_target!(|data: &[u8]| {
    let Some(text) = kompoz_fuzz::text(data) else { return };
    let mut parser = PathParser::new();
    let path = parser.parse_path_string(text).to_path();
    let _ = path.get_bounds();
});
