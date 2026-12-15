//! WebP decoded a row at a time (stage 19 WP-K), so that a picture wanted smaller is scaled down as it is decoded,
//! never held whole: lossy (VP8) three rows of macroblocks at a time, lossless (VP8L) in a window of what its
//! backward references reach, an alpha chunk row by row beside its picture.
//!
//! The decoders are image-webp 0.2.4's (<https://github.com/image-rs/image-webp>, MIT or Apache-2.0), changed to give
//! their rows out as they are done (each change marked "(KompozR)"): the VP8 decoder's frame buffers are a window of
//! three macroblock rows, its loop filter run a row behind, its fancy upsampling a row at a time; the VP8L decoder's
//! pixels a power-of-two window, its inverse transforms applied a row at a time (each predictor with its row above).
//! Their pixels are image-webp's (libwebp's arithmetic), to the bit.

// (image-webp's code as it is but for the changes marked "(KompozR)": its own style kept.)
#[allow(clippy::chunks_exact_to_as_chunks, clippy::collapsible_if)]
mod huffman;
#[allow(clippy::chunks_exact_to_as_chunks, clippy::collapsible_if)]
mod loop_filter;
#[allow(clippy::chunks_exact_to_as_chunks, clippy::collapsible_if)]
mod lossless;
#[allow(clippy::chunks_exact_to_as_chunks, clippy::collapsible_if)]
mod lossless_transform;
#[allow(clippy::chunks_exact_to_as_chunks, clippy::collapsible_if)]
mod transform;
#[allow(clippy::chunks_exact_to_as_chunks, clippy::collapsible_if)]
mod vp8;
#[allow(clippy::chunks_exact_to_as_chunks, clippy::collapsible_if)]
mod vp8_arithmetic_decoder;
#[allow(clippy::chunks_exact_to_as_chunks, clippy::collapsible_if)]
mod yuv;

use std::collections::VecDeque;
use std::io::Cursor;

/// Why a WebP couldn't be decoded (image-webp's errors, those its decoders give).
#[derive(Debug)]
#[allow(dead_code)]
pub(crate) enum DecodingError {
    IoError(std::io::Error),
    LosslessSignatureInvalid(u8),
    VersionNumberInvalid(u8),
    InvalidColorCacheBits(u8),
    HuffmanError,
    BitStreamError,
    TransformError,
    Vp8MagicInvalid([u8; 3]),
    NotEnoughInitData,
    ColorSpaceInvalid(u8),
    LumaPredictionModeInvalid(i8),
    IntraPredictionModeInvalid(i8),
    ChromaPredictionModeInvalid(i8),
    InconsistentImageSizes,
    UnsupportedFeature(String),
}

impl From<std::io::Error> for DecodingError {
    fn from(e: std::io::Error) -> DecodingError {
        DecodingError::IoError(e)
    }
}

/// A still picture's parts in a WebP's bytes (a file's, or an animation frame's chunks).
#[derive(Clone, Copy)]
pub(super) struct Picture<'a> {
    pub(super) width: usize,
    pub(super) height: usize,
    /// Its `ALPH` chunk's content, for a lossy one.
    alpha: Option<&'a [u8]>,
    /// Its `VP8 ` or `VP8L` chunk's content.
    data: &'a [u8],
    lossless: bool,
}

fn le24(b: &[u8], at: usize) -> Option<u32> {
    let b = b.get(at..at + 3)?;
    Some(u32::from_le_bytes([b[0], b[1], b[2], 0]))
}

/// The RIFF chunk at `at`: its kind, its content's start and end, where the next one is (none: cut short).
fn chunk(b: &[u8], at: usize) -> Option<(&[u8], usize, usize, usize)> {
    let kind = b.get(at..at + 4)?;
    let size = u32::from_le_bytes(b.get(at + 4..at + 8)?.try_into().ok()?) as usize;
    let (start, end) = (at + 8, (at + 8).checked_add(size)?);
    (end <= b.len()).then_some((kind, start, end, end + (size & 1)))
}

/// The size a `VP8 ` or `VP8L` chunk's content says.
fn picture_size(data: &[u8], lossless: bool) -> Option<(usize, usize)> {
    if lossless {
        if *data.first()? != 0x2f {
            return None;
        }
        let bits = u32::from_le_bytes(data.get(1..5)?.try_into().ok()?);
        Some(((bits & 0x3fff) as usize + 1, ((bits >> 14) & 0x3fff) as usize + 1))
    } else {
        if data.get(3..6)? != [0x9d, 0x01, 0x2a] {
            return None;
        }
        let w = u16::from_le_bytes([data[6], *data.get(7)?]) & 0x3fff;
        let h = u16::from_le_bytes([*data.get(8)?, *data.get(9)?]) & 0x3fff;
        Some((w as usize, h as usize))
    }
}

impl<'a> Picture<'a> {
    /// The picture of chunks from `at` on (an `ALPH` then a `VP8 `, or a `VP8L`; others before them skipped).
    fn of_chunks(b: &'a [u8], mut at: usize) -> Option<Picture<'a>> {
        let mut alpha = None;
        while let Some((kind, start, end, next)) = chunk(b, at) {
            match kind {
                b"ALPH" if alpha.is_none() => alpha = Some(&b[start..end]),
                b"VP8 " | b"VP8L" => {
                    let lossless = kind == b"VP8L";
                    let data = &b[start..end];
                    let (width, height) = picture_size(data, lossless)?;
                    let alpha = if lossless { None } else { alpha };
                    return Some(Picture { width, height, alpha, data, lossless });
                }
                b"ANMF" => return None,
                _ => {}
            }
            at = next;
        }
        None
    }

    /// A WebP file's picture: a simple one's (lossy, lossless), an extended one's (with alpha); none for an animated
    /// one (its frames are [`frame`](Self::frame)'s) or another file.
    pub(super) fn of_file(b: &'a [u8]) -> Option<Picture<'a>> {
        if b.get(..4)? != b"RIFF" || b.get(8..12)? != b"WEBP" {
            return None;
        }
        let (kind, start, end, next) = chunk(b, 12)?;
        if kind == b"VP8X" {
            if end - start < 10 || b[start] & 2 != 0 {
                return None; // (animated)
            }
            let (width, height) = (le24(b, start + 4)? as usize + 1, le24(b, start + 7)? as usize + 1);
            let picture = Picture::of_chunks(b, next)?;
            return ((picture.width, picture.height) == (width, height)).then_some(picture);
        }
        Picture::of_chunks(b, 12)
    }

    /// An animation frame's picture: its chunks (an `ANMF`'s after its header), `width` x `height` as it says.
    pub(super) fn frame(chunks: &'a [u8], width: usize, height: usize) -> Option<Picture<'a>> {
        let picture = Picture::of_chunks(chunks, 0)?;
        ((picture.width, picture.height) == (width, height)).then_some(picture)
    }

    /// Its rows from the top, each given to `row` as its number and its RGBA pixels (straight alpha, 255 where it has
    /// none); none if it can't be decoded (rows given until then).
    pub(super) fn decode_rows(&self, row: &mut dyn FnMut(usize, &mut [u8])) -> Option<()> {
        if self.width == 0 || self.height == 0 {
            return None;
        }
        if self.lossless {
            let mut decoder = lossless::LosslessDecoder::new(Cursor::new(self.data));
            return decoder.decode_rows(self.width as u32, self.height as u32, false, row).ok();
        }
        let mut vp8 = vp8::Vp8Decoder::with_header(Cursor::new(self.data)).ok()?;
        if vp8.size() != (self.width, self.height) {
            return None;
        }
        let Some(alpha) = self.alpha else {
            return vp8.decode_rows(row).ok();
        };
        // The alpha chunk's rows and the picture's, each as they come, put together a row at a time.
        let mut joined = Joined { vp8, rgb: VecDeque::new(), alphas: VecDeque::new(), next: 0, spare: Vec::new() };
        let mut alpha_rows = AlphaRows::new(alpha, self.width, self.height)?;
        alpha_rows.decode(&mut |_, a| joined.alpha_row(a, row))?;
        // (Every alpha row met its picture's.)
        (joined.next == self.height).then_some(())
    }
}

/// A lossy picture's rows met with its alpha chunk's.
struct Joined<'a> {
    vp8: vp8::Vp8Decoder<Cursor<&'a [u8]>>,
    /// The picture's rows decoded before their alpha's (each RGBA), and the alpha rows before their picture's.
    rgb: VecDeque<Vec<u8>>,
    alphas: VecDeque<Vec<u8>>,
    /// The next row given out.
    next: usize,
    spare: Vec<Vec<u8>>,
}

impl Joined<'_> {
    /// Alpha row after alpha row: the picture decoded as far as it, each row with its alpha given to `row`.
    fn alpha_row(&mut self, alpha: &[u8], row: &mut dyn FnMut(usize, &mut [u8])) -> Option<()> {
        let mut kept = self.spare.pop().unwrap_or_default();
        kept.clear();
        kept.extend_from_slice(alpha);
        self.alphas.push_back(kept);
        while !self.alphas.is_empty() {
            if self.rgb.is_empty() {
                if !self.vp8.rows_left() {
                    return None;
                }
                let (rgb, spare) = (&mut self.rgb, &mut self.spare);
                self.vp8
                    .decode_next_rows(&mut |_, pixels| {
                        let mut kept = spare.pop().unwrap_or_default();
                        kept.clear();
                        kept.extend_from_slice(pixels);
                        rgb.push_back(kept);
                    })
                    .ok()?;
                continue;
            }
            let (mut pixels, a) = (self.rgb.pop_front()?, self.alphas.pop_front()?);
            for (p, a) in pixels.as_chunks_mut::<4>().0.iter_mut().zip(&a) {
                p[3] = *a;
            }
            row(self.next, &mut pixels);
            self.next += 1;
            self.spare.extend([pixels, a]);
        }
        Some(())
    }
}

/// An `ALPH` chunk's rows: raw or lossless (its green), unfiltered as its filter says.
struct AlphaRows<'a> {
    data: &'a [u8],
    width: usize,
    height: usize,
    filter: u8,
    lossless: bool,
}

impl<'a> AlphaRows<'a> {
    fn new(chunk: &'a [u8], width: usize, height: usize) -> Option<AlphaRows<'a>> {
        let info = *chunk.first()?;
        let (preprocessing, filter, compression) = ((info >> 4) & 3, (info >> 2) & 3, info & 3);
        if preprocessing > 1 || compression > 1 {
            return None;
        }
        Some(AlphaRows { data: &chunk[1..], width, height, filter, lossless: compression == 1 })
    }

    /// Its rows in turn into `row` (number, alphas); none if it can't be decoded, or `row` says none.
    fn decode(&mut self, row: &mut dyn FnMut(usize, &[u8]) -> Option<()>) -> Option<()> {
        let (w, h, filter) = (self.width, self.height, self.filter);
        let (mut above, mut current) = (vec![0u8; w], vec![0u8; w]);
        let mut ok = true;
        let mut put = |y: usize, filtered: &[u8]| {
            if ok {
                unfilter(filter, y, &above, filtered, &mut current);
                ok = row(y, &current).is_some();
                std::mem::swap(&mut above, &mut current);
            }
        };
        if self.lossless {
            let mut decoder = lossless::LosslessDecoder::new(Cursor::new(self.data));
            let mut green = vec![0u8; w];
            decoder
                .decode_rows(w as u32, h as u32, true, &mut |y, rgba| {
                    for (g, p) in green.iter_mut().zip(rgba.as_chunks::<4>().0) {
                        *g = p[1];
                    }
                    put(y, &green);
                })
                .ok()?;
        } else {
            let rows = self.data.get(..w * h)?;
            for (y, filtered) in rows.chunks_exact(w).enumerate() {
                put(y, filtered);
            }
        }
        ok.then_some(())
    }
}

/// An alpha row unfiltered (image-webp's `get_alpha_predictor`, the WebP container's filters): each value its
/// predictor's plus what is stored; `above`, the row above's values (unused for row 0).
fn unfilter(filter: u8, y: usize, above: &[u8], filtered: &[u8], out: &mut [u8]) {
    for x in 0..out.len() {
        let left = if x > 0 { out[x - 1] } else { 0 };
        let predictor = match (filter, x, y) {
            (0, _, _) | (_, 0, 0) => 0,
            // Horizontal: the left one (the first column's from above).
            (1, 0, _) => above[0],
            (1, _, _) => left,
            // Vertical: the one above (the first row's from the left).
            (2, _, 0) => left,
            (2, _, _) => above[x],
            // Gradient: left + above - above left, clamped (the first row's and column's as horizontal and vertical).
            (_, 0, _) => above[0],
            (_, _, 0) => left,
            _ => (left as i16 + above[x] as i16 - above[x - 1] as i16).clamp(0, 255) as u8,
        };
        out[x] = predictor.wrapping_add(filtered[x]);
    }
}
