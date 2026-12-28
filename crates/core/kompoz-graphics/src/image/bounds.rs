//! (stage 20) An image file's size read from its header alone, nothing decoded (Android's `BitmapFactory.Options`
//! with `inJustDecodeBounds = true`): what a file manager's details show ("4000 × 3000") where the bitmap it decodes
//! is scaled down. Every format [`decode_image`](super::decode_image) reads — JPEG (its first SOF marker, past the
//! APPn segments), PNG (IHDR), WebP (`VP8 `, `VP8L`, `VP8X`), GIF (its logical screen, grown by its first frame as
//! the decoder grows it), BMP (a top-down one's negative height too) — and HEIF and AVIF, whose pictures the platforms
//! decode (their primary item's `ispe`; the platform's decoder asked only where that can't be read). The size as
//! shown, with the file's EXIF orientation (a HEIF's `irot` and `imir`) read by the same code
//! [`decode_image_oriented`](super::decode_image_oriented) reads it with, so the two can't disagree.
//!
//! Only the head is read, through a reader of a few kilobytes at a time: what lies between (a JPEG's big APPn
//! segments, a WebP's picture before its `EXIF` chunk, a HEIF's `mdat` before its `meta`) is seeked past, never read
//! — a 50 MB photo on a network disk costs a few reads.

use super::exif::{ExifOrientation, ExifOrientationPolicy, exif_block_orientation, heif_transform, is_heif_brand};
use crate::geometry::IntSize;
use std::fs::File;
use std::io::{BufReader, Cursor, Read, Seek, SeekFrom};
use std::path::Path;
use std::sync::RwLock;

/// What is read at a time.
const BUFFER: usize = 4 << 10;
/// The most of an EXIF block read for its orientation (a JPEG's APP1 is at most 64 KiB; the orientation is in the
/// first IFD, right after the TIFF header, in every camera's file).
const EXIF_MAX: u64 = 64 << 10;
/// The most of a HEIF's `meta` box read (an iPhone's, of 48 tiles and a thumbnail: a few kilobytes).
const META_MAX: u64 = 16 << 20;
/// The most of a HEIF read whole for the platform's decoder, where its boxes can't be read.
const FALLBACK_MAX: u64 = 256 << 20;
/// The most segments, chunks or boxes walked past before giving up (a broken file's endless little ones).
const STEPS_MAX: usize = 4096;
/// The most bytes that aren't a marker skipped between a JPEG's segments (as its decoder skips them), and the most
/// of a GIF's extensions walked through before its first frame.
const SKIPPED_MAX: u64 = 1 << 20;

/// What an image file's header says (BitmapFactory's `outWidth`, `outHeight` and `outMimeType` after
/// `inJustDecodeBounds`), nothing decoded: [`decode_image_bounds`].
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct ImageBounds {
    /// The picture's width and height as stored (its orientation not applied, as BitmapFactory's `outWidth` and
    /// `outHeight`).
    pub width: i32,
    pub height: i32,
    /// What its EXIF orientation (a HEIF's `irot` and `imir`) does to show it upright, as the policy it was read with
    /// reads it.
    pub orientation: ExifOrientation,
    /// Its format's MIME type: `image/jpeg`, `image/png`, `image/webp`, `image/gif`, `image/bmp`, `image/heif`,
    /// `image/avif` (BitmapFactory's `outMimeType`).
    pub mime_type: &'static str,
}

impl ImageBounds {
    /// Its size as shown: its width and height swapped where its orientation turns it a quarter (5-8).
    pub fn size(&self) -> IntSize {
        let (width, height) = self.orientation.shown_size(self.width, self.height);
        IntSize { width, height }
    }
}

/// An image file's size as shown, read from its header alone (Android's `BitmapFactory.Options(inJustDecodeBounds =
/// true)`, then its EXIF orientation applied as a viewer shows it): JPEG, PNG, WebP, GIF, BMP, HEIF and AVIF. Its
/// EXIF orientation read in every format that holds one, PNG's `eXIf` too ([`ExifOrientationPolicy::RespectAll`];
/// another policy: [`decode_image_bounds`]). Only the head of the file read, what lies between seeked past; none for
/// another file, one that can't be opened, or a header that can't be read.
///
/// `path` a file's; on Android a `content://` URI's too (a document the system's picker gave, opened through its
/// provider, read the same way).
pub fn image_size(path: impl AsRef<Path>) -> Option<IntSize> {
    let path = path.as_ref();
    let opener = *FILE_OPENER.read().unwrap_or_else(|e| e.into_inner());
    match (opener, path.to_str()) {
        (Some(open), Some(uri)) if uri.contains("://") => image_size_of_reader(open(uri)?),
        _ => image_size_of_reader(File::open(path).ok()?),
    }
}

/// The same of an image file's bytes.
pub fn image_size_of_bytes(bytes: &[u8]) -> Option<IntSize> {
    image_size_of_reader(Cursor::new(bytes))
}

/// The same of an image file read from `reader`, from where it is (its position after: anywhere in the file).
pub fn image_size_of_reader<R: Read + Seek>(reader: R) -> Option<IntSize> {
    decode_image_bounds(reader, ExifOrientationPolicy::RespectAll).map(|bounds| bounds.size())
}

/// What an image file's header says (Android's `BitmapFactory.decodeStream` with `inJustDecodeBounds = true`): its
/// size as stored, its format, and its EXIF orientation where `policy` reads it (as
/// [`decode_image_oriented`](super::decode_image_oriented) does: [`ImageBounds::size`] is the size of the bitmap that
/// decodes at its full size). Read from where `reader` is (its position after: anywhere in the file), a few kilobytes
/// at a time, what lies between seeked past; none for another file or a header that can't be read.
pub fn decode_image_bounds<R: Read + Seek>(reader: R, policy: ExifOrientationPolicy) -> Option<ImageBounds> {
    let mut head = Head::new(reader);
    let header = read_header(&mut head, policy, true)?;
    let orientation = header.orientation.unwrap_or(ExifOrientation::NORMAL);
    let mime_type = header.format.mime_type();
    let stored = match header.size {
        Some(size) => Some(size),
        // A HEIF or AVIF whose boxes can't be read: the platform's decoder asked, of the whole file.
        None if matches!(header.format, Format::Heif { .. }) => {
            let fallback = (*BOUNDS_FALLBACK.read().unwrap_or_else(|e| e.into_inner()))?;
            head.seek_to(0)?;
            let bytes = head.read_up_to(FALLBACK_MAX + 1)?;
            if bytes.len() as u64 > FALLBACK_MAX {
                return None;
            }
            let (width, height) = fallback(&bytes)?;
            let orientation = super::exif::exif_orientation(&bytes, policy);
            return (width > 0 && height > 0).then_some(ImageBounds { width, height, orientation, mime_type });
        }
        None => None,
    }?;
    let (width, height) = (i32::try_from(stored.0).ok()?, i32::try_from(stored.1).ok()?);
    (width > 0 && height > 0).then_some(ImageBounds { width, height, orientation, mime_type })
}

// ---- The platform's part ---------------------------------------------------------------------------------------------

/// What a file the platform opens is read through: a file, or its bytes.
#[doc(hidden)]
pub trait SeekRead: Read + Seek {}

impl<T: Read + Seek> SeekRead for T {}

/// What opens a file named by a URI ([`set_image_file_opener`]).
#[doc(hidden)]
pub type ImageFileOpener = fn(&str) -> Option<Box<dyn SeekRead>>;

static FILE_OPENER: RwLock<Option<ImageFileOpener>> = RwLock::new(None);

/// Sets what opens, for [`image_size`], a file named by a URI rather than a path (Android's `content://` URIs,
/// through their provider: a file descriptor of the document, or its bytes where the provider gives a pipe); none:
/// only paths. The platform sets it as it starts.
#[doc(hidden)]
pub fn set_image_file_opener(opener: Option<ImageFileOpener>) {
    *FILE_OPENER.write().unwrap_or_else(|e| e.into_inner()) = opener;
}

static BOUNDS_FALLBACK: RwLock<Option<fn(&[u8]) -> Option<(i32, i32)>>> = RwLock::new(None);

/// Sets what tells, for [`decode_image_bounds`], the size as stored (its `irot` and `imir` not applied) of a HEIF or
/// AVIF whose boxes can't be read here, from the whole file: the platform's decoder (its bounds); none: such a file
/// has no size. The platform sets it with its decoder of the formats KompozR's decoders lack.
#[doc(hidden)]
pub fn set_image_bounds_fallback(fallback: Option<fn(&[u8]) -> Option<(i32, i32)>>) {
    *BOUNDS_FALLBACK.write().unwrap_or_else(|e| e.into_inner()) = fallback;
}

// ---- Reading the head ------------------------------------------------------------------------------------------------

/// A reader read a few kilobytes at a time, its position (from where it started) kept here: skips within what was
/// read cost nothing, others are seeks.
pub(super) struct Head<R: Read + Seek> {
    reader: BufReader<R>,
    /// Where it started in the reader (none where the reader can't tell).
    start: Option<u64>,
    at: u64,
    /// Whether a read that failed part way left `at` behind where the reader is.
    lost: bool,
}

impl<R: Read + Seek> Head<R> {
    pub(super) fn new(reader: R) -> Head<R> {
        let mut reader = BufReader::with_capacity(BUFFER, reader);
        let start = reader.stream_position().ok();
        Head { reader, start, at: 0, lost: false }
    }

    fn bytes<const N: usize>(&mut self) -> Option<[u8; N]> {
        let mut out = [0; N];
        if self.reader.read_exact(&mut out).is_err() {
            self.lost = true;
            return None;
        }
        self.at += N as u64;
        Some(out)
    }

    fn byte(&mut self) -> Option<u8> {
        self.bytes::<1>().map(|[b]| b)
    }

    fn be16(&mut self) -> Option<u16> {
        self.bytes().map(u16::from_be_bytes)
    }

    fn be32(&mut self) -> Option<u32> {
        self.bytes().map(u32::from_be_bytes)
    }

    fn le32(&mut self) -> Option<u32> {
        self.bytes().map(u32::from_le_bytes)
    }

    /// Up to `n` bytes (fewer where the file ends first).
    fn read_up_to(&mut self, n: u64) -> Option<Vec<u8>> {
        let mut out = Vec::new();
        let read = (&mut self.reader).take(n).read_to_end(&mut out);
        self.at += out.len() as u64;
        if read.is_err() {
            self.lost = true;
            return None;
        }
        Some(out)
    }

    /// Exactly `n` bytes.
    fn read_exactly(&mut self, n: u64) -> Option<Vec<u8>> {
        self.read_up_to(n).filter(|b| b.len() as u64 == n)
    }

    /// Past `n` bytes (a seek, unless they were read already).
    fn skip(&mut self, n: u64) -> Option<()> {
        let to = self.at.checked_add(n)?;
        self.seek_to(to)
    }

    /// To `to` bytes from where it started.
    fn seek_to(&mut self, to: u64) -> Option<()> {
        if self.lost {
            let from = self.start?.checked_add(to)?;
            self.reader.seek(SeekFrom::Start(from)).ok()?;
            self.lost = false;
        } else {
            let by = i64::try_from(to as i128 - self.at as i128).ok()?;
            self.reader.seek_relative(by).ok()?;
        }
        self.at = to;
        Some(())
    }
}

// ---- The formats -----------------------------------------------------------------------------------------------------

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum Format {
    Jpeg,
    Png,
    WebP,
    Gif,
    Bmp,
    /// HEIF or AVIF (an ISO base media file of images, by its major brand).
    Heif {
        avif: bool,
    },
}

impl Format {
    /// What a file starting with `b` is (as [`decode_image`](super::decode_image) tells them, and HEIF by its brand).
    fn of(b: &[u8]) -> Option<Format> {
        if b.starts_with(&[0xFF, 0xD8, 0xFF]) {
            Some(Format::Jpeg)
        } else if b.starts_with(super::codec::PNG_SIGNATURE) {
            Some(Format::Png)
        } else if b.len() >= 12 && &b[..4] == b"RIFF" && &b[8..12] == b"WEBP" {
            Some(Format::WebP)
        } else if super::gif::is_gif(b) {
            Some(Format::Gif)
        } else if b.starts_with(b"BM") {
            Some(Format::Bmp)
        } else if b.len() >= 12 && &b[4..8] == b"ftyp" && is_heif_brand(&b[8..12]) {
            Some(Format::Heif { avif: matches!(&b[8..12], b"avif" | b"avis") })
        } else {
            None
        }
    }

    fn mime_type(self) -> &'static str {
        match self {
            Format::Jpeg => "image/jpeg",
            Format::Png => "image/png",
            Format::WebP => "image/webp",
            Format::Gif => "image/gif",
            Format::Bmp => "image/bmp",
            Format::Heif { avif: false } => "image/heif",
            Format::Heif { avif: true } => "image/avif",
        }
    }

    /// Whether `policy` reads this format's EXIF orientation.
    fn orientation_read(self, policy: ExifOrientationPolicy) -> bool {
        !matches!(
            (policy, self),
            (ExifOrientationPolicy::Ignore, _)
                | (_, Format::Gif | Format::Bmp)
                | (ExifOrientationPolicy::RespectPerformant, Format::Png)
        )
    }
}

/// What a file's header says, as far as it was read.
pub(super) struct Header {
    pub format: Format,
    /// Its picture's width and height as stored.
    pub size: Option<(u32, u32)>,
    /// Its orientation, where the policy reads it and it has one.
    pub orientation: Option<ExifOrientation>,
}

/// A file's format, and its size (where `want_size`) and orientation (where `policy` reads it) from its header: the
/// one reading of both [`decode_image_bounds`] and [`exif_orientation`](super::exif_orientation) (what
/// [`decode_image_oriented`](super::decode_image_oriented) turns a picture by). None for a file of no format known
/// here.
pub(super) fn read_header<R: Read + Seek>(
    head: &mut Head<R>,
    policy: ExifOrientationPolicy,
    want_size: bool,
) -> Option<Header> {
    let first = head.read_up_to(16)?;
    let format = Format::of(&first)?;
    let want_orientation = format.orientation_read(policy);
    head.seek_to(0)?;
    let mut found = Found { size: None, orientation: None };
    if want_size || want_orientation {
        // (Whatever was read before something couldn't be is what the header says.)
        let _ = match format {
            Format::Jpeg => jpeg(head, &mut found, want_size, want_orientation),
            Format::Png => png(head, &mut found, want_orientation),
            Format::WebP => webp(head, &mut found, want_orientation),
            Format::Gif => gif(head, &mut found),
            Format::Bmp => bmp(head, &mut found),
            Format::Heif { .. } => heif(head, &mut found, want_orientation),
        };
    }
    let size = found.size.filter(|&(w, h)| w > 0 && h > 0 && w <= i32::MAX as u32 && h <= i32::MAX as u32);
    let orientation = found.orientation.filter(|o| want_orientation && (1..=8).contains(&o.0));
    Some(Header { format, size, orientation })
}

struct Found {
    size: Option<(u32, u32)>,
    orientation: Option<ExifOrientation>,
}

/// The orientation of an EXIF block of `length` bytes where the head is (its first [`EXIF_MAX`] read).
fn exif_block<R: Read + Seek>(head: &mut Head<R>, length: u64) -> Option<ExifOrientation> {
    exif_block_orientation(&head.read_up_to(length.min(EXIF_MAX))?)
}

/// A JPEG's first frame's size (its SOF marker's, any of them: baseline, progressive, the kinds not decoded too), and
/// its first APP1 `Exif` segment's orientation, both before its first scan. Bytes between segments that aren't a
/// marker are skipped, as its decoder skips them.
fn jpeg<R: Read + Seek>(head: &mut Head<R>, found: &mut Found, want_size: bool, want_orientation: bool) -> Option<()> {
    head.skip(2)?; // (SOI)
    let mut exif_seen = false;
    let mut skipped = 0u64;
    for _ in 0..STEPS_MAX {
        if (found.size.is_some() || !want_size) && (exif_seen || !want_orientation) {
            return Some(());
        }
        // The next marker: past what isn't one, and fill bytes.
        let mut code = head.byte()?;
        loop {
            while code != 0xFF {
                skipped += 1;
                if skipped > SKIPPED_MAX {
                    return None;
                }
                code = head.byte()?;
            }
            while code == 0xFF {
                code = head.byte()?;
            }
            if code != 0 {
                break; // (0: a stuffed byte, not a marker)
            }
            code = head.byte()?;
        }
        if matches!(code, 0x01..=0xBF | 0xD0..=0xD8) {
            continue; // (no segment)
        }
        if code == 0xD9 || code == 0xDA {
            return Some(()); // (the end, or the first scan: what tells of the picture came before)
        }
        let length = head.be16()?.checked_sub(2)? as u64;
        match code {
            0xC0..=0xC3 | 0xC5..=0xC7 | 0xC9..=0xCB | 0xCD..=0xCF if found.size.is_none() && length >= 5 => {
                let [_precision, h1, h0, w1, w0] = head.bytes()?;
                found.size = Some((u16::from_be_bytes([w1, w0]) as u32, u16::from_be_bytes([h1, h0]) as u32));
                head.skip(length - 5)?;
            }
            0xE1 if want_orientation && !exif_seen => {
                let segment = head.read_exactly(length)?;
                if segment.starts_with(b"Exif\0\0") {
                    exif_seen = true;
                    found.orientation = exif_block_orientation(&segment);
                }
            }
            _ => head.skip(length)?,
        }
    }
    Some(())
}

/// A PNG's IHDR's size, and its `eXIf` chunk's orientation (before its image data, as libpng reads it).
fn png<R: Read + Seek>(head: &mut Head<R>, found: &mut Found, want_orientation: bool) -> Option<()> {
    head.skip(8)?;
    for first in std::iter::once(true).chain(std::iter::repeat_n(false, STEPS_MAX)) {
        let (length, kind) = (head.be32()? as u64, head.bytes::<4>()?);
        let next = head.at.checked_add(length + 4)?; // (its CRC after it)
        match &kind {
            // (the first chunk, as the PNG specification has it)
            b"IHDR" if first && length >= 8 => found.size = Some((head.be32()?, head.be32()?)),
            b"eXIf" if want_orientation => {
                found.orientation = exif_block(head, length);
                return Some(());
            }
            b"IDAT" | b"IEND" => return Some(()),
            _ => {}
        }
        if !want_orientation {
            return Some(());
        }
        head.seek_to(next)?;
    }
    Some(())
}

/// A WebP's size (an extended one's canvas, `VP8X`; a simple one's picture, `VP8 ` or `VP8L`), and its `EXIF` chunk's
/// orientation, wherever it is (after an animation's frames, too: the chunks between are seeked past; looked for
/// whatever `VP8X`'s flags say, as writers that put one in without its flag aren't rare).
fn webp<R: Read + Seek>(head: &mut Head<R>, found: &mut Found, want_orientation: bool) -> Option<()> {
    head.skip(12)?;
    for _ in 0..STEPS_MAX {
        let (kind, length) = (head.bytes::<4>()?, head.le32()? as u64);
        let next = head.at.checked_add(length + (length & 1))?;
        match &kind {
            b"VP8X" if found.size.is_none() => {
                let [_flags, _, _, _, w0, w1, w2, h0, h1, h2] = head.bytes()?;
                let le24 = |a: u8, b: u8, c: u8| u32::from_le_bytes([a, b, c, 0]) + 1;
                found.size = Some((le24(w0, w1, w2), le24(h0, h1, h2)));
            }
            b"VP8 " if found.size.is_none() => {
                // (a picture that isn't one has no size: its EXIF chunk is still looked for)
                let [_, _, _, s0, s1, s2, w0, w1, h0, h1] = head.bytes()?;
                let side = |a: u8, b: u8| (u16::from_le_bytes([a, b]) & 0x3FFF) as u32;
                found.size = ([s0, s1, s2] == [0x9D, 0x01, 0x2A]).then_some((side(w0, w1), side(h0, h1)));
            }
            b"VP8L" if found.size.is_none() => {
                let [signature, b0, b1, b2, b3] = head.bytes()?;
                let bits = u32::from_le_bytes([b0, b1, b2, b3]);
                found.size = (signature == 0x2F).then_some(((bits & 0x3FFF) + 1, ((bits >> 14) & 0x3FFF) + 1));
            }
            b"EXIF" => {
                found.orientation = exif_block(head, length);
                return Some(());
            }
            _ => {}
        }
        if found.size.is_some() && !want_orientation {
            return Some(());
        }
        head.seek_to(next)?;
    }
    Some(())
}

/// A GIF's size as its decoder takes it: its logical screen, grown to hold its first frame. Where that frame can't be
/// reached (its extensions too long, the file cut short), the logical screen.
fn gif<R: Read + Seek>(head: &mut Head<R>, found: &mut Found) -> Option<()> {
    let [_, _, _, _, _, _, w0, w1, h0, h1, flags, _, _] = head.bytes()?;
    let (width, height) = (u16::from_le_bytes([w0, w1]) as u32, u16::from_le_bytes([h0, h1]) as u32);
    found.size = Some((width, height));
    if flags & 0x80 != 0 {
        head.skip(6 << (flags & 7))?; // (the global color table)
    }
    let mut walked = 0u64;
    for _ in 0..STEPS_MAX {
        match head.byte()? {
            0 => {} // (a stray terminator)
            0x21 => {
                head.byte()?; // (its label)
                loop {
                    let n = head.byte()? as u64;
                    walked += n + 1;
                    if n == 0 {
                        break;
                    }
                    if walked > SKIPPED_MAX {
                        return Some(());
                    }
                    head.skip(n)?;
                }
            }
            0x2C => {
                let [x0, x1, y0, y1, fw0, fw1, fh0, fh1] = head.bytes()?;
                let le = |a: u8, b: u8| u16::from_le_bytes([a, b]) as u32;
                found.size = Some((width.max(le(x0, x1) + le(fw0, fw1)), height.max(le(y0, y1) + le(fh0, fh1))));
                return Some(());
            }
            _ => return Some(()), // (the trailer, or what isn't a GIF's)
        }
    }
    Some(())
}

/// A BMP's size: Windows' headers' (a negative height: the rows top-down) and OS/2's.
fn bmp<R: Read + Seek>(head: &mut Head<R>, found: &mut Found) -> Option<()> {
    head.skip(14)?;
    let header = head.bytes::<4>().map(u32::from_le_bytes)?;
    let (width, height) = if header == 12 {
        let [w0, w1, h0, h1] = head.bytes()?;
        (u16::from_le_bytes([w0, w1]) as i64, i16::from_le_bytes([h0, h1]) as i64)
    } else if (40..=124).contains(&header) {
        let [w0, w1, w2, w3, h0, h1, h2, h3] = head.bytes()?;
        (i32::from_le_bytes([w0, w1, w2, w3]) as i64, i32::from_le_bytes([h0, h1, h2, h3]) as i64)
    } else {
        return None;
    };
    if width > 0 {
        found.size = Some((u32::try_from(width).ok()?, u32::try_from(height.abs()).ok()?));
    }
    Some(())
}

/// A HEIF's (or AVIF's) primary item's size as stored (its `ispe`), and its orientation (its `irot` and `imir`, else
/// its `Exif` item's tag, as [`exif_orientation`](super::exif_orientation) has always read it): its top-level boxes
/// walked to its `meta`, which alone is read (the `mdat` before it seeked past), and the `Exif` item's first bytes.
fn heif<R: Read + Seek>(head: &mut Head<R>, found: &mut Found, want_orientation: bool) -> Option<()> {
    let meta = 'find: {
        for _ in 0..STEPS_MAX {
            let size32 = head.be32()? as u64;
            let kind = head.bytes::<4>()?;
            // (its length, none for the last box, which runs to the file's end)
            let length = match size32 {
                1 => Some(head.bytes().map(u64::from_be_bytes)?.checked_sub(16)?),
                0 => None,
                s => Some(s.checked_sub(8)?),
            };
            match (&kind, length) {
                (b"meta", Some(length)) if length <= META_MAX => break 'find head.read_exactly(length)?,
                (b"meta", None) => {
                    let meta = head.read_up_to(META_MAX + 1)?;
                    break 'find (meta.len() as u64 <= META_MAX).then_some(meta)?;
                }
                (b"meta", Some(_)) | (_, None) => return None,
                (_, Some(length)) => head.skip(length)?,
            }
        }
        return None;
    };
    let m = &meta[..];
    let boxes = super::exif::iso_children(m, 4, m.len()); // (a full box: version and flags first)
    let primary = super::exif::primary_item(m, &boxes)?;
    found.size = super::heif::spatial_extent(m, &boxes, primary).map(|(w, h)| (w as u32, h as u32));
    if !want_orientation {
        return Some(());
    }
    if let Some(o) = heif_transform(m, &boxes, primary) {
        found.orientation = Some(o);
        return Some(());
    }
    let (offset, length) = super::exif::heif_exif_location(m, &boxes)?;
    head.seek_to(offset)?;
    // (the item: a 4-byte offset to the TIFF header past it, then the block)
    let skip = head.be32()? as u64;
    head.skip(skip)?;
    let rest = if length == 0 { EXIF_MAX } else { length.checked_sub(4 + skip)? };
    found.orientation = exif_block(head, rest);
    Some(())
}
