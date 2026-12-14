//! Decoding: the QR codes in a picture (a camera's frame, a screenshot, a file) found and read, in pure Rust. The
//! picture is turned dark and light by local thresholds ([`binarize`]), the finder patterns looked for along its rows
//! and confirmed across ([`detect`]), each likely three of them taken as a code's corners, its side estimated, its
//! alignment pattern looked for, its modules sampled through the perspective that maps them ([`transform`]), then read
//! ([`read`]): format and version information, the mask, Reed–Solomon's correction, the segments. A code light on dark
//! is found too (the picture read inverted when nothing was), and a mirrored one.

mod binarize;
mod detect;
mod read;
mod transform;

use crate::QrErrorCorrection;
use kompoz_graphics::{ImageBitmap, Offset};
use transform::Point;

/// A QR code read from a picture.
#[derive(Clone, PartialEq, Debug, kompoz_runtime::KotlinProperties)]
pub struct QrScanResult {
    /// What it says: its byte segments as UTF-8 where they are (or as their ECI says), else ISO 8859-1.
    pub text: String,
    /// Its data as bytes (digits and alphanumeric characters as ASCII; kanji as Shift JIS).
    pub bytes: Vec<u8>,
    /// Its version, 1–40.
    pub version: u8,
    pub error_correction: QrErrorCorrection,
    /// Where its corners are in the picture (px): top left, top right, bottom right, bottom left, as the code has
    /// them.
    pub corners: [Offset; 4],
}

/// The QR codes in a picture of `width` × `height` luminances (8 bits each, row by row, `stride` bytes from one row to
/// the next): each code once, the clearest first. A camera's Y plane is such a picture.
pub fn decode_qr_codes_luminance(width: usize, height: usize, stride: usize, luminance: &[u8]) -> Vec<QrScanResult> {
    if width == 0 || height == 0 || stride < width || luminance.len() < stride * (height - 1) + width {
        return Vec::new();
    }
    let packed: std::borrow::Cow<[u8]> = if stride == width {
        std::borrow::Cow::Borrowed(&luminance[..width * height])
    } else {
        std::borrow::Cow::Owned((0..height).flat_map(|y| &luminance[y * stride..y * stride + width]).copied().collect())
    };
    let img = binarize::binarize(width, height, &packed);
    let found = decode_image(&img);
    if !found.is_empty() {
        return found;
    }
    decode_image(&img.inverted())
}

/// The QR codes in a bitmap (its pixels' luminance), as [`decode_qr_codes_luminance`] finds them.
///
/// Kotlin: `decodeQrCodes(bitmap: ImageBitmap): List<QrScanResult>`
pub fn decode_qr_codes(bitmap: &ImageBitmap) -> Vec<QrScanResult> {
    let (w, h) = (bitmap.width() as usize, bitmap.height() as usize);
    let rgba = bitmap.pixels();
    decode_qr_codes_luminance(w, h, w, &luminance_of_rgba(w, h, &rgba))
}

/// The first QR code in a bitmap, none if it has none.
///
/// Kotlin: `decodeQrCode(bitmap: ImageBitmap): QrScanResult?`
pub fn decode_qr_code(bitmap: &ImageBitmap) -> Option<QrScanResult> {
    decode_qr_codes(bitmap).into_iter().next()
}

/// The luminance of straight RGBA pixels (BT.601's weights; transparent pixels light, as a code drawn on nothing is
/// seen over a light page).
pub fn luminance_of_rgba(width: usize, height: usize, rgba: &[u8]) -> Vec<u8> {
    rgba.as_chunks::<4>()
        .0
        .iter()
        .take(width * height)
        .map(|p| {
            let y = (77 * p[0] as u32 + 150 * p[1] as u32 + 29 * p[2] as u32) >> 8;
            let a = p[3] as u32;
            ((y * a + 255 * (255 - a)) / 255) as u8
        })
        .collect()
}

/// Every code found in a dark and light image.
fn decode_image(img: &binarize::BitImage) -> Vec<QrScanResult> {
    let finders = detect::find_finders(img);
    if finders.len() < 3 {
        return Vec::new();
    }
    let mut used = vec![false; finders.len()];
    let mut out: Vec<QrScanResult> = Vec::new();
    for (tries, corners) in detect::triples(&finders).into_iter().enumerate() {
        if tries >= 24 {
            break;
        }
        if corners.used.iter().any(|&i| used[i]) {
            continue;
        }
        if let Some(r) = decode_at(img, &corners) {
            corners.used.iter().for_each(|&i| used[i] = true);
            if !out.iter().any(|o| o.bytes == r.bytes && o.corners[0].distance_to(r.corners[0]) < 4.0) {
                out.push(r);
            }
        }
    }
    out
}

/// The code at three finders, trying the sides it could have.
fn decode_at(img: &binarize::BitImage, corners: &detect::Corners) -> Option<QrScanResult> {
    let (module, sides) = detect::dimensions(img, corners);
    let mut tried = Vec::new();
    let mut queue = sides;
    while let Some(side) = queue.first().copied() {
        queue.remove(0);
        if tried.contains(&side) {
            continue;
        }
        tried.push(side);
        // (through the alignment pattern found, else, or where that reads nothing — something over it, a fourth
        // eye, a logo —, through the finders alone)
        let mut read = Err(read::ReadError::Errors);
        let mut mapping = detect::mapping(img, corners, side, module, true);
        for aligned in [true, false] {
            if !aligned {
                if side <= 21 {
                    break;
                }
                mapping = detect::mapping(img, corners, side, module, false);
            }
            let modules = detect::sample(img, &mapping, side);
            read = read::read(side, &modules);
            if matches!(read, Ok(_) | Err(read::ReadError::Side(_))) {
                break;
            }
        }
        match read {
            Ok(r) => {
                let d = side as f32;
                let corner = |x: f32, y: f32| {
                    let p = mapping.map(Point::new(x, y));
                    Offset::new(p.x, p.y)
                };
                let mut corners = [corner(0.0, 0.0), corner(d, 0.0), corner(d, d), corner(0.0, d)];
                if r.mirrored {
                    corners.swap(1, 3);
                }
                return Some(QrScanResult {
                    text: r.text,
                    bytes: r.bytes,
                    version: r.version,
                    error_correction: r.error_correction,
                    corners,
                });
            }
            Err(read::ReadError::Side(s)) => queue.insert(0, s),
            Err(_) => {}
        }
    }
    None
}

trait Distance {
    fn distance_to(self, other: Self) -> f32;
}

impl Distance for Offset {
    fn distance_to(self, other: Offset) -> f32 {
        ((self.x - other.x).powi(2) + (self.y - other.y).powi(2)).sqrt()
    }
}
