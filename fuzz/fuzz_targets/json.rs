//! KompozR's JSON reader (kompoz-json, kotlinx.serialization.json's element API: what an app reads from another
//! app's local API, a server, a file): any bytes are an element or an error with its place, never a panic; an element
//! read is written back (compact and pretty) as text that reads as the same element.
#![no_main]

use kompoz_json::{Json, JsonElement};
use libfuzzer_sys::fuzz_target;

fuzz_target!(|data: &[u8]| {
    let Ok(text) = std::str::from_utf8(data) else { return };
    let Ok(element) = Json.try_parse_to_json_element(text) else { return };
    let compact = element.to_string();
    let again = Json.try_parse_to_json_element(&compact).expect("the compact text reads again");
    assert_eq!(again, element);
    let pretty = Json::new(|j| j.pretty_print = true);
    let written = pretty.try_encode_to_string_with(JsonElement::serializer(), &element).expect("written");
    assert_eq!(Json.try_parse_to_json_element(&written).expect("the pretty text reads again"), element);
});
