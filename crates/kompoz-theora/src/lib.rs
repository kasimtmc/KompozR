//! KompozR's own Theora decoder, in safe Rust, written from Xiph.Org's Theora I specification (no libtheora code):
//! the three header packets, intra and inter frames in every pixel format (4:2:0, 4:2:2, 4:4:4), the loop
//! filter, any frame size and picture region. Its output matches libtheora's (and FFmpeg's) bit for bit.
//!
//! ```no_run
//! # fn demo(file: &[u8]) -> Result<(), kompoz_theora::Error> {
//! use kompoz_theora::{ogg::OggReader, TheoraDecoder};
//! let mut ogg = OggReader::new();
//! ogg.push(file);
//! let (serial, headers) = ogg.theora_headers().expect("a Theora stream");
//! let mut decoder = TheoraDecoder::new(headers.iter().map(|h| h.as_slice()))?;
//! while let Some(packet) = ogg.next_packet() {
//!     if packet.serial == serial {
//!         let frame = decoder.decode(&packet.data)?;
//!         // frame.planes[i]: offset and stride into frame.data; frame.visible: the part shown.
//!     }
//! }
//! # Ok(()) }
//! ```
//!
//! A [`Frame`] is the decoder's reference buffer itself (shared, never copied): three 8-bit planes in one buffer,
//! top row first, each plane's offset and stride given, what a renderer uploads plane by plane and converts on the
//! GPU. The decoder keeps a small pool of buffers and reuses one once every frame made from it has been dropped.

mod bits;
mod decoder;
mod headers;
mod huffman;
pub mod ogg;
mod recon;

use std::fmt;
use std::ops::Deref;
use std::sync::Arc;

pub use decoder::TheoraDecoder;
pub use headers::{ColorSpace, Comments, Info, PixelFormat};

/// What went wrong.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum Error {
    /// The packet isn't a Theora header (its first bytes aren't a header type and "theora").
    NotTheora,
    /// The stream's specification version isn't 3.2.x.
    UnsupportedVersion(u8, u8, u8),
    /// A header is malformed.
    BadHeader(&'static str),
    /// A header packet was given to [`TheoraDecoder::decode`] (a stream's headers can be repeated; skip it).
    HeaderPacket,
    /// An inter frame came before any key frame (after the start or a [`TheoraDecoder::reset`]): skip packets
    /// until a key frame.
    NoKeyframe,
    /// A frame's data is malformed (the decoder's reference frames are kept as they were).
    Corrupt(&'static str),
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Error::NotTheora => write!(f, "not a Theora header"),
            Error::UnsupportedVersion(a, b, c) => write!(f, "Theora version {a}.{b}.{c} isn't supported (3.2.x is)"),
            Error::BadHeader(what) => write!(f, "malformed Theora header: {what}"),
            Error::HeaderPacket => write!(f, "a Theora header packet where a frame was expected"),
            Error::NoKeyframe => write!(f, "a Theora inter frame without a key frame before it"),
            Error::Corrupt(what) => write!(f, "malformed Theora frame: {what}"),
        }
    }
}

impl std::error::Error for Error {}

pub type Result<T> = std::result::Result<T, Error>;

/// A frame's pixels: one buffer holding its three planes (and a border around each, which the decoder uses for
/// motion vectors pointing outside the frame). Shared: cloning it is cheap, and the decoder reuses the buffer once
/// no clone is left. Implements `AsRef<[u8]>`, so it can be handed to a renderer as the planes' bytes as it is.
#[derive(Clone)]
pub struct FrameData(pub(crate) Arc<Vec<u8>>);

impl Deref for FrameData {
    type Target = [u8];
    fn deref(&self) -> &[u8] {
        &self.0
    }
}

impl AsRef<[u8]> for FrameData {
    fn as_ref(&self) -> &[u8] {
        &self.0
    }
}

impl fmt::Debug for FrameData {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "FrameData({} bytes)", self.0.len())
    }
}

/// One plane of a [`Frame`]: where its top-left sample is in [`Frame::data`], the bytes from a row to the next, and
/// its size in samples (the whole coded plane; [`Frame::visible`] says what is shown).
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct Plane {
    pub offset: usize,
    pub stride: usize,
    pub width: u32,
    pub height: u32,
}

/// A rectangle in luma samples, from the top-left corner.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Default)]
pub struct Rect {
    pub x: u32,
    pub y: u32,
    pub width: u32,
    pub height: u32,
}

/// How chroma is subsampled: log2 of the factor each way ((1, 1) for 4:2:0, (1, 0) for 4:2:2, (0, 0) for 4:4:4).
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct Subsampling {
    pub x: u8,
    pub y: u8,
}

/// Where chroma samples sit relative to luma's (Theora's: centred between the luma samples they cover in each
/// subsampled direction — "center" siting, as JPEG and MPEG-1 — and co-sited in a direction not subsampled).
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct ChromaSiting {
    pub horizontal_center: bool,
    pub vertical_center: bool,
}

/// How a frame's values are colours.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct ColorInfo {
    pub space: ColorSpace,
    /// Whether the values use the full 0..255 range (never in Theora: Y' 16..235, Cb/Cr 16..240).
    pub full_range: bool,
    /// ITU-T H.273's `(colour_primaries, transfer_characteristics, matrix_coefficients)` for it.
    pub h273: (u8, u8, u8),
    pub chroma_siting: ChromaSiting,
}

/// A decoded frame: planar Y'CbCr, 8 bits a sample, top row first.
#[derive(Clone, Debug)]
pub struct Frame {
    /// The three planes' bytes (Y', Cb, Cr) as [`Frame::planes`] lay them out.
    pub data: FrameData,
    pub planes: [Plane; 3],
    /// The coded frame's size (plane 0's), a multiple of 16 each way.
    pub width: u32,
    pub height: u32,
    /// The picture region: the part of the coded frame shown.
    pub visible: Rect,
    /// The bits of a sample's value (always 8 here; a field so frames of every decoder look alike).
    pub bit_depth: u8,
    pub subsampling: Subsampling,
    pub color: ColorInfo,
    /// The pixel aspect ratio; (1, 1) when the stream doesn't say.
    pub pixel_aspect: (u32, u32),
    /// Whether this is a key (intra) frame.
    pub keyframe: bool,
    /// Whether this frame is the previous one again (an empty packet: a dropped frame the encoder repeated).
    pub repeated: bool,
}

impl Frame {
    /// Row `y` (from the top) of plane `plane`, the plane's whole width.
    pub fn row(&self, plane: usize, y: u32) -> &[u8] {
        let p = &self.planes[plane];
        let start = p.offset + y as usize * p.stride;
        &self.data[start..start + p.width as usize]
    }

    /// The visible part of plane `plane` (as [`Frame::visible`] says, its chroma rounded outwards): `(x, y, width,
    /// height)` in that plane's samples.
    pub fn visible_in_plane(&self, plane: usize) -> (u32, u32, u32, u32) {
        let v = self.visible;
        if plane == 0 {
            return (v.x, v.y, v.width, v.height);
        }
        let (sx, sy) = (self.subsampling.x as u32, self.subsampling.y as u32);
        let (x0, y0) = (v.x >> sx, v.y >> sy);
        let (x1, y1) = ((v.x + v.width + (1 << sx) - 1) >> sx, (v.y + v.height + (1 << sy) - 1) >> sy);
        (x0, y0, x1 - x0, y1 - y0)
    }

    /// The visible part's samples, packed plane after plane (Y', Cb, Cr) without padding: FFmpeg's `rawvideo`
    /// layout of the frame (what tests compare with).
    pub fn to_packed_visible(&self) -> Vec<u8> {
        let mut out = Vec::new();
        for plane in 0..3 {
            let (x, y, width, height) = self.visible_in_plane(plane);
            for row in y..y + height {
                out.extend_from_slice(&self.row(plane, row)[x as usize..(x + width) as usize]);
            }
        }
        out
    }
}

/// Whether a packet is a Theora header packet (identification, comment or setup).
pub fn is_header_packet(packet: &[u8]) -> bool {
    packet.len() >= 7 && packet[0] & 0x80 != 0 && &packet[1..7] == b"theora"
}
