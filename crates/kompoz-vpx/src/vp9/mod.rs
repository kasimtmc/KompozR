//! KompozR's VP9 decoder.

use crate::{Frame, Result};

/// A VP9 decoder.
pub struct Vp9Decoder {}

impl Default for Vp9Decoder {
    fn default() -> Self {
        Vp9Decoder::new()
    }
}

impl Vp9Decoder {
    pub fn new() -> Vp9Decoder {
        Vp9Decoder {}
    }

    pub fn decode(&mut self, _data: &[u8]) -> Result<Option<Frame>> {
        Err(crate::Error::Unsupported("not yet"))
    }
}
