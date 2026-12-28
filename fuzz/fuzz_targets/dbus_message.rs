//! KompozR's own D-Bus client's wire decoder (what the bus, or a peer, sends: the portal's, the AT-SPI bridge's,
//! the tray's and the media controls' messages): any bytes are a message or an error, never a panic; a message
//! decoded is encoded back to the same bytes. Signatures and bus addresses (an environment variable's) likewise.
#![no_main]

use kompoz_platform_sys::linux::dbus::{Message, Type, parse_address};
use libfuzzer_sys::fuzz_target;

fuzz_target!(|data: &[u8]| {
    let _ = Message::length(data);
    if let Ok(m) = Message::decode(data) {
        let _ = m.signature();
        let _ = m.error_text();
        if let Ok(bytes) = m.encode(m.serial) {
            // (compared as bytes: a double's NaN is a value the wire carries, bit for bit, but never `==` itself)
            let back = Message::decode(&bytes).expect("a decoded message, encoded again, decodes");
            assert_eq!(back.encode(m.serial).ok(), Some(bytes), "a decoded message encodes back to itself");
        }
    }
    if let Some(text) = kompoz_fuzz::text(data) {
        if let Ok(types) = Type::parse(text) {
            let mut again = String::new();
            for t in &types {
                t.write_signature(&mut again);
            }
            assert_eq!(again, text, "a signature parsed writes back as itself");
        }
        let _ = parse_address(text);
    }
});
