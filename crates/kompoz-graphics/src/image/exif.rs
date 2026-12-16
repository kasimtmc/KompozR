//! An image file's EXIF orientation (JPEG's APP1, WebP's `EXIF` chunk, PNG's `eXIf`, HEIF's and AVIF's `Exif` item
//! and their `irot`/`imir` properties), and pixels turned and mirrored as it says: what Coil's
//! `ExifOrientationStrategy` reads and applies (through Android's ExifInterface).

use super::codec::RgbaImage;

/// Which files' EXIF orientation is applied as they are decoded (Coil's `ExifOrientationStrategy`).
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Default)]
pub enum ExifOrientationPolicy {
    /// None: the pixels as stored (Coil's `IGNORE`; BitmapFactory's and `decode_image`'s way).
    #[default]
    Ignore,
    /// JPEG's, WebP's and HEIF's (and AVIF's) only, the formats cameras write it in and where reading it costs little
    /// (Coil's `RESPECT_PERFORMANT`, its default).
    RespectPerformant,
    /// Every format's that can hold it, PNG's `eXIf` too (Coil's `RESPECT_ALL`).
    RespectAll,
}

/// What a file's orientation does to its stored pixels to show them upright: EXIF's 1-8 (1: nothing; 2: mirrored
/// left to right; 3: turned 180°; 4: mirrored top to bottom; 5: transposed; 6: turned 90° clockwise; 7: transversed;
/// 8: turned 90° counter-clockwise).
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Default)]
pub struct ExifOrientation(pub u16);

impl ExifOrientation {
    pub const NORMAL: ExifOrientation = ExifOrientation(1);

    /// Whether it turns the picture a quarter (5-8): the shown width is the stored height.
    pub const fn swaps_sides(self) -> bool {
        matches!(self.0, 5..=8)
    }

    /// Whether it changes anything (2-8).
    pub const fn changes(self) -> bool {
        matches!(self.0, 2..=8)
    }

    /// The size shown for a stored `width` x `height`.
    pub const fn shown_size(self, width: i32, height: i32) -> (i32, i32) {
        if self.swaps_sides() { (height, width) } else { (width, height) }
    }
}

/// The kind of file, by its first bytes, as far as orientation goes.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Kind {
    Jpeg,
    WebP,
    Png,
    /// HEIF or AVIF (an ISO base media file of images).
    Heif,
}

fn kind(bytes: &[u8]) -> Option<Kind> {
    if bytes.starts_with(&[0xFF, 0xD8, 0xFF]) {
        Some(Kind::Jpeg)
    } else if bytes.len() >= 12 && &bytes[..4] == b"RIFF" && &bytes[8..12] == b"WEBP" {
        Some(Kind::WebP)
    } else if bytes.starts_with(super::codec::PNG_SIGNATURE) {
        Some(Kind::Png)
    } else if bytes.len() >= 12 && &bytes[4..8] == b"ftyp" && is_heif_brand(&bytes[8..12]) {
        Some(Kind::Heif)
    } else {
        None
    }
}

fn is_heif_brand(brand: &[u8]) -> bool {
    matches!(brand, b"heic" | b"heix" | b"heim" | b"heis" | b"hevc" | b"hevx" | b"mif1" | b"msf1" | b"avif" | b"avis")
}

/// The orientation `policy` has a file of these bytes shown at (normal where it reads none, or the file has none).
pub fn exif_orientation(bytes: &[u8], policy: ExifOrientationPolicy) -> ExifOrientation {
    let found = match (policy, kind(bytes)) {
        (ExifOrientationPolicy::Ignore, _) | (_, None) => None,
        (ExifOrientationPolicy::RespectPerformant, Some(Kind::Png)) => None,
        (_, Some(Kind::Jpeg)) => jpeg_orientation(bytes),
        (_, Some(Kind::WebP)) => webp_orientation(bytes),
        (_, Some(Kind::Png)) => png_orientation(bytes),
        (_, Some(Kind::Heif)) => heif_orientation(bytes),
    };
    found.filter(|o| (1..=8).contains(&o.0)).unwrap_or(ExifOrientation::NORMAL)
}

// ---- Reading it ----------------------------------------------------------------------------------------------------

pub(super) fn be16(b: &[u8], at: usize) -> Option<u16> {
    Some(u16::from_be_bytes(b.get(at..at + 2)?.try_into().ok()?))
}

pub(super) fn be32(b: &[u8], at: usize) -> Option<u32> {
    Some(u32::from_be_bytes(b.get(at..at + 4)?.try_into().ok()?))
}

fn be64(b: &[u8], at: usize) -> Option<u64> {
    Some(u64::from_be_bytes(b.get(at..at + 8)?.try_into().ok()?))
}

fn le32(b: &[u8], at: usize) -> Option<u32> {
    Some(u32::from_le_bytes(b.get(at..at + 4)?.try_into().ok()?))
}

/// A TIFF structure's (EXIF's) orientation tag (0x0112) of its first IFD.
fn tiff_orientation(tiff: &[u8]) -> Option<ExifOrientation> {
    let little = match tiff.get(..2)? {
        b"II" => true,
        b"MM" => false,
        _ => return None,
    };
    let u16_at = |at: usize| -> Option<u16> {
        let b: [u8; 2] = tiff.get(at..at + 2)?.try_into().ok()?;
        Some(if little { u16::from_le_bytes(b) } else { u16::from_be_bytes(b) })
    };
    let u32_at = |at: usize| -> Option<u32> {
        let b: [u8; 4] = tiff.get(at..at + 4)?.try_into().ok()?;
        Some(if little { u32::from_le_bytes(b) } else { u32::from_be_bytes(b) })
    };
    if u16_at(2)? != 42 {
        return None;
    }
    let ifd = u32_at(4)? as usize;
    let count = u16_at(ifd)? as usize;
    for i in 0..count.min(512) {
        let entry = ifd + 2 + i * 12;
        if u16_at(entry)? == 0x0112 {
            // (type SHORT, one value, held in the entry itself)
            return Some(ExifOrientation(u16_at(entry + 8)?));
        }
    }
    None
}

/// An `Exif\0\0`-headed block's (JPEG's APP1, HEIF's item after its offset) TIFF orientation; one without the header
/// (WebP's and PNG's chunks hold the TIFF structure itself, though some writers put the header in too).
fn exif_block_orientation(block: &[u8]) -> Option<ExifOrientation> {
    tiff_orientation(tiff_of(block))
}

/// A block's TIFF structure: past its `Exif\0\0` header, if it has one.
fn tiff_of(block: &[u8]) -> &[u8] {
    block.strip_prefix(b"Exif\0\0").unwrap_or(block)
}

/// A file's EXIF metadata (what Android's ExifInterface reads): the TIFF structure of a JPEG's APP1 `Exif` segment,
/// a WebP's `EXIF` chunk, a PNG's `eXIf` chunk, a HEIF's or AVIF's `Exif` item; none if it has none. What
/// [`encode_jpeg_with`](super::encode_jpeg_with) puts into the JPEG it writes (`JpegOptions::exif`): a photo's
/// metadata — camera, date, place — kept through an edit.
pub fn read_exif(bytes: &[u8]) -> Option<Vec<u8>> {
    let block = match kind(bytes)? {
        Kind::Jpeg => jpeg_exif(bytes),
        Kind::WebP => webp_exif(bytes),
        Kind::Png => png_exif(bytes),
        Kind::Heif => heif_exif(bytes),
    }?;
    let tiff = tiff_of(block);
    matches!(tiff.get(..2), Some(b"II" | b"MM")).then(|| tiff.to_vec())
}

/// EXIF metadata (a TIFF structure, as [`read_exif`] reads it) with its orientation tag set to `orientation` (added
/// to its first IFD if it has none): normal once the pixels were turned upright as it said (decoded with
/// [`decode_image_oriented`](super::decode_image_oriented), written again), as Android's
/// `ExifInterface.setAttribute(TAG_ORIENTATION, …)` sets it. None for what isn't a TIFF structure.
pub fn exif_with_orientation(exif: &[u8], orientation: ExifOrientation) -> Option<Vec<u8>> {
    let little = match exif.get(..2)? {
        b"II" => true,
        b"MM" => false,
        _ => return None,
    };
    let u16_at = |at: usize| -> Option<u16> {
        let b: [u8; 2] = exif.get(at..at + 2)?.try_into().ok()?;
        Some(if little { u16::from_le_bytes(b) } else { u16::from_be_bytes(b) })
    };
    let u32_at = |at: usize| -> Option<u32> {
        let b: [u8; 4] = exif.get(at..at + 4)?.try_into().ok()?;
        Some(if little { u32::from_le_bytes(b) } else { u32::from_be_bytes(b) })
    };
    let put16 =
        |out: &mut Vec<u8>, v: u16| out.extend_from_slice(&if little { v.to_le_bytes() } else { v.to_be_bytes() });
    let put32 =
        |out: &mut Vec<u8>, v: u32| out.extend_from_slice(&if little { v.to_le_bytes() } else { v.to_be_bytes() });
    if u16_at(2)? != 42 {
        return None;
    }
    let ifd = u32_at(4)? as usize;
    let count = u16_at(ifd)? as usize;
    let entries = ifd + 2;
    exif.get(entries..entries + count * 12 + 4)?;
    // An orientation entry: SHORT, one value, held in the entry itself (left-justified).
    let entry = |out: &mut Vec<u8>| {
        put16(out, 0x0112);
        put16(out, 3);
        put32(out, 1);
        put16(out, orientation.0);
        put16(out, 0);
    };
    let mut out = exif.to_vec();
    if let Some(i) = (0..count).find(|&i| u16_at(entries + i * 12) == Some(0x0112)) {
        let mut e = Vec::with_capacity(12);
        entry(&mut e);
        out[entries + i * 12..entries + i * 12 + 12].copy_from_slice(&e);
        return Some(out);
    }
    if orientation == ExifOrientation::NORMAL {
        return Some(out); // (none: normal already)
    }
    // A new first IFD after the rest, its entries the old one's with the orientation's in tag order (what the others
    // point to stays where it is); the header pointed at it.
    if !out.len().is_multiple_of(2) {
        out.push(0);
    }
    let at = u32::try_from(out.len()).ok()?;
    put16(&mut out, count as u16 + 1);
    let mut placed = false;
    for i in 0..count {
        let e = entries + i * 12;
        if !placed && u16_at(e)? > 0x0112 {
            entry(&mut out);
            placed = true;
        }
        out.extend_from_slice(&exif[e..e + 12]);
    }
    if !placed {
        entry(&mut out);
    }
    out.extend_from_slice(&exif[entries + count * 12..entries + count * 12 + 4]); // (the next IFD)
    let mut header = Vec::with_capacity(4);
    put32(&mut header, at);
    out[4..8].copy_from_slice(&header);
    Some(out)
}

fn jpeg_orientation(b: &[u8]) -> Option<ExifOrientation> {
    jpeg_exif(b).and_then(exif_block_orientation)
}

/// A JPEG's APP1 `Exif` segment (with its header).
fn jpeg_exif(b: &[u8]) -> Option<&[u8]> {
    let mut at = 2;
    while at + 4 <= b.len() {
        if b[at] != 0xFF {
            return None;
        }
        let marker = b[at + 1];
        if marker == 0xFF {
            at += 1; // (fill byte)
            continue;
        }
        if marker == 0xD8 || (0xD0..=0xD7).contains(&marker) || marker == 0x01 {
            at += 2;
            continue;
        }
        if marker == 0xDA || marker == 0xD9 {
            return None; // (the picture's data: the metadata comes before it)
        }
        let length = be16(b, at + 2)? as usize;
        let segment = b.get(at + 4..at + 2 + length)?;
        if marker == 0xE1 && segment.starts_with(b"Exif\0\0") {
            return Some(segment);
        }
        at += 2 + length;
    }
    None
}

fn webp_orientation(b: &[u8]) -> Option<ExifOrientation> {
    webp_exif(b).and_then(exif_block_orientation)
}

/// A WebP's `EXIF` chunk.
fn webp_exif(b: &[u8]) -> Option<&[u8]> {
    let mut at = 12;
    while at + 8 <= b.len() {
        let size = le32(b, at + 4)? as usize;
        if &b[at..at + 4] == b"EXIF" {
            return b.get(at + 8..at + 8 + size);
        }
        at += 8 + size + (size & 1);
    }
    None
}

fn png_orientation(b: &[u8]) -> Option<ExifOrientation> {
    png_exif(b).and_then(exif_block_orientation)
}

/// A PNG's `eXIf` chunk (before its image data, as libpng reads it).
fn png_exif(b: &[u8]) -> Option<&[u8]> {
    let mut at = 8;
    while at + 8 <= b.len() {
        let size = be32(b, at)? as usize;
        let kind = &b[at + 4..at + 8];
        if kind == b"eXIf" {
            return b.get(at + 8..at + 8 + size);
        }
        if kind == b"IDAT" || kind == b"IEND" {
            return None; // (eXIf must come before the image data to count, as libpng reads it)
        }
        at += 12 + size;
    }
    None
}

/// An ISO box at `at` in `b`: its type, where its content starts and where the box ends.
fn iso_box(b: &[u8], at: usize, end: usize) -> Option<([u8; 4], usize, usize)> {
    let size32 = be32(b, at)? as u64;
    let kind: [u8; 4] = b.get(at + 4..at + 8)?.try_into().ok()?;
    let (size, header) = match size32 {
        1 => (be64(b, at + 8)?, 16),
        0 => ((end - at) as u64, 8),
        s => (s, 8),
    };
    let box_end = at.checked_add(usize::try_from(size).ok()?)?;
    if size < header as u64 || box_end > end {
        return None;
    }
    Some((kind, at + header, box_end))
}

/// The boxes directly in `b[start..end]`.
pub(super) fn iso_children(b: &[u8], start: usize, end: usize) -> Vec<([u8; 4], usize, usize)> {
    let mut boxes = Vec::new();
    let mut at = start;
    while at + 8 <= end {
        let Some(found) = iso_box(b, at, end) else { break };
        at = found.2;
        boxes.push(found);
        if boxes.len() > 4096 {
            break;
        }
    }
    boxes
}

pub(super) fn child(boxes: &[([u8; 4], usize, usize)], kind: &[u8; 4]) -> Option<(usize, usize)> {
    boxes.iter().find(|(k, _, _)| k == kind).map(|&(_, s, e)| (s, e))
}

/// A HEIF's (or AVIF's) orientation as it is shown: its primary item's `irot` and `imir` properties if it has them
/// (what HEIF decoders apply), else its `Exif` item's tag.
fn heif_orientation(b: &[u8]) -> Option<ExifOrientation> {
    let top = iso_children(b, 0, b.len());
    let (meta_start, meta_end) = child(&top, b"meta")?;
    let meta = iso_children(b, meta_start + 4, meta_end); // (a full box: version and flags first)
    let primary = child(&meta, b"pitm")
        .and_then(|(s, _)| if b[s] == 0 { be16(b, s + 4).map(u32::from) } else { be32(b, s + 4) })?;
    if let Some(o) = heif_transform(b, &meta, primary) {
        return Some(o);
    }
    exif_block_orientation(heif_exif_in(b, &meta)?)
}

/// A HEIF's (or AVIF's) primary item's `irot` and `imir` as the EXIF orientation that shows its stored picture
/// upright; none for another file, or one with neither (its EXIF item's orientation not looked at: no decoder applies
/// that). For a platform's decoder that applies them itself, to give back the stored picture.
pub fn heif_transformation(b: &[u8]) -> Option<ExifOrientation> {
    if !(b.len() >= 12 && &b[4..8] == b"ftyp" && is_heif_brand(&b[8..12])) {
        return None;
    }
    let top = iso_children(b, 0, b.len());
    let (meta_start, meta_end) = child(&top, b"meta")?;
    let meta = iso_children(b, meta_start + 4, meta_end);
    let primary = child(&meta, b"pitm")
        .and_then(|(s, _)| if b[s] == 0 { be16(b, s + 4).map(u32::from) } else { be32(b, s + 4) })?;
    heif_transform(b, &meta, primary)
}

/// A HEIF's (or AVIF's) `Exif` item's block.
fn heif_exif(b: &[u8]) -> Option<&[u8]> {
    let top = iso_children(b, 0, b.len());
    let (meta_start, meta_end) = child(&top, b"meta")?;
    let meta = iso_children(b, meta_start + 4, meta_end);
    heif_exif_in(b, &meta)
}

fn heif_exif_in<'b>(b: &'b [u8], meta: &[([u8; 4], usize, usize)]) -> Option<&'b [u8]> {
    let exif_item = heif_exif_item(b, meta)?;
    let (data_start, data_end) = heif_item_extent(b, meta, exif_item)?;
    let data = b.get(data_start..data_end)?;
    // (the item: a 4-byte offset to the TIFF header past it, then the block)
    let skip = be32(data, 0)? as usize;
    data.get(4 + skip..)
}

/// The primary item's `irot` (counter-clockwise quarter turns) and `imir` (axis) as an EXIF orientation; none if
/// it has neither.
fn heif_transform(b: &[u8], meta: &[([u8; 4], usize, usize)], item: u32) -> Option<ExifOrientation> {
    let (iprp_start, iprp_end) = child(meta, b"iprp")?;
    let iprp = iso_children(b, iprp_start, iprp_end);
    let (ipco_start, ipco_end) = child(&iprp, b"ipco")?;
    let properties = iso_children(b, ipco_start, ipco_end);
    let (ipma_start, _) = child(&iprp, b"ipma")?;
    let version = b[ipma_start];
    let flags = be32(b, ipma_start)? & 0xFF_FFFF;
    let count = be32(b, ipma_start + 4)?;
    let mut at = ipma_start + 8;
    let mut rotation = 0u8;
    let mut mirror: Option<u8> = None;
    for _ in 0..count.min(65536) {
        let (id, id_len) = if version < 1 { (be16(b, at)? as u32, 2) } else { (be32(b, at)?, 4) };
        at += id_len;
        let associations = *b.get(at)?;
        at += 1;
        for _ in 0..associations {
            let index = if flags & 1 != 0 {
                let v = be16(b, at)? & 0x7FFF;
                at += 2;
                v as usize
            } else {
                let v = b.get(at)? & 0x7F;
                at += 1;
                v as usize
            };
            if id != item || index == 0 {
                continue;
            }
            let Some(&(kind, start, _)) = properties.get(index - 1) else { continue };
            match &kind {
                b"irot" => rotation = b.get(start)? & 3,
                b"imir" => mirror = Some(b.get(start)? & 1),
                _ => {}
            }
        }
        if id == item {
            break;
        }
    }
    if rotation == 0 && mirror.is_none() {
        return None;
    }
    // HEIF applies the rotation (counter-clockwise) first, then the mirror (0: about a vertical axis, top to
    // bottom; 1: about a horizontal axis, left to right) — as EXIF orientations:
    Some(ExifOrientation(match (rotation, mirror) {
        (0, None) => 1,
        (1, None) => 8,
        (2, None) => 3,
        (3, None) => 6,
        (0, Some(0)) => 4,
        (0, Some(_)) => 2,
        (1, Some(0)) => 5,
        (1, Some(_)) => 7,
        (2, Some(0)) => 2,
        (2, Some(_)) => 4,
        (3, Some(0)) => 7,
        (_, Some(_)) => 5,
        _ => 1,
    }))
}

/// The number of the `iinf` item of type `Exif`.
fn heif_exif_item(b: &[u8], meta: &[([u8; 4], usize, usize)]) -> Option<u32> {
    let (iinf_start, iinf_end) = child(meta, b"iinf")?;
    let version = b[iinf_start];
    let first = iinf_start + 4 + if version == 0 { 2 } else { 4 };
    for (kind, start, _) in iso_children(b, first, iinf_end) {
        if &kind != b"infe" {
            continue;
        }
        let v = b[start];
        if v < 2 {
            continue;
        }
        let (id, after) =
            if v == 2 { (be16(b, start + 4)? as u32, start + 6) } else { (be32(b, start + 4)?, start + 8) };
        // (then a protection index of 2 bytes and the item's type)
        if b.get(after + 2..after + 6)? == b"Exif" {
            return Some(id);
        }
    }
    None
}

/// Where item `item`'s bytes are in the file (its first extent; `iloc` construction method 0, the file itself).
fn heif_item_extent(b: &[u8], meta: &[([u8; 4], usize, usize)], item: u32) -> Option<(usize, usize)> {
    let (start, _) = child(meta, b"iloc")?;
    let version = b[start];
    let sizes = be16(b, start + 4)?;
    let (offset_size, length_size, base_size) =
        ((sizes >> 12) as usize, ((sizes >> 8) & 15) as usize, ((sizes >> 4) & 15) as usize);
    let index_size = if version >= 1 { (sizes & 15) as usize } else { 0 };
    let read = |at: usize, n: usize| -> Option<u64> {
        match n {
            0 => Some(0),
            4 => be32(b, at).map(u64::from),
            8 => be64(b, at),
            _ => None,
        }
    };
    let mut at = start + 6;
    let count = if version < 2 {
        let c = be16(b, at)? as u32;
        at += 2;
        c
    } else {
        let c = be32(b, at)?;
        at += 4;
        c
    };
    for _ in 0..count.min(65536) {
        let id = if version < 2 {
            let v = be16(b, at)? as u32;
            at += 2;
            v
        } else {
            let v = be32(b, at)?;
            at += 4;
            v
        };
        let method = if version >= 1 {
            let m = be16(b, at)? & 15;
            at += 2;
            m
        } else {
            0
        };
        at += 2; // (data reference index)
        let base = read(at, base_size)?;
        at += base_size;
        let extents = be16(b, at)? as usize;
        at += 2;
        let mut first: Option<(u64, u64)> = None;
        for _ in 0..extents {
            at += index_size;
            let offset = read(at, offset_size)?;
            at += offset_size;
            let length = read(at, length_size)?;
            at += length_size;
            first.get_or_insert((offset, length));
        }
        if id == item {
            let (offset, length) = first?;
            if method != 0 {
                return None;
            }
            let s = usize::try_from(base + offset).ok()?;
            let e = if length == 0 { b.len() } else { s.checked_add(usize::try_from(length).ok()?)? };
            return (e <= b.len()).then_some((s, e));
        }
    }
    None
}

// ---- Applying it ---------------------------------------------------------------------------------------------------

/// `image` turned and mirrored upright as `orientation` says.
pub fn apply_exif_orientation(image: RgbaImage, orientation: ExifOrientation) -> RgbaImage {
    if !orientation.changes() || image.width <= 0 || image.height <= 0 {
        return image;
    }
    let (w, h) = (image.width as usize, image.height as usize);
    if image.rgba.len() < w * h * 4 {
        return image;
    }
    let (ow, oh) = if orientation.swaps_sides() { (h, w) } else { (w, h) };
    let mut out = vec![0u8; ow * oh * 4];
    for y in 0..h {
        for x in 0..w {
            // Where stored pixel (x, y) goes when shown.
            let (dx, dy) = match orientation.0 {
                2 => (w - 1 - x, y),
                3 => (w - 1 - x, h - 1 - y),
                4 => (x, h - 1 - y),
                5 => (y, x),
                6 => (h - 1 - y, x),
                7 => (h - 1 - y, w - 1 - x),
                8 => (y, w - 1 - x),
                _ => (x, y),
            };
            let s = (y * w + x) * 4;
            let d = (dy * ow + dx) * 4;
            out[d..d + 4].copy_from_slice(&image.rgba[s..s + 4]);
        }
    }
    RgbaImage { width: ow as i32, height: oh as i32, rgba: out }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A TIFF block (big- or little-endian) with one orientation entry.
    fn tiff(o: u16, little: bool) -> Vec<u8> {
        let mut t = Vec::new();
        let w16 = |t: &mut Vec<u8>, v: u16| t.extend(if little { v.to_le_bytes() } else { v.to_be_bytes() });
        let w32 = |t: &mut Vec<u8>, v: u32| t.extend(if little { v.to_le_bytes() } else { v.to_be_bytes() });
        t.extend(if little { b"II" } else { b"MM" });
        w16(&mut t, 42);
        w32(&mut t, 8);
        w16(&mut t, 1);
        w16(&mut t, 0x0112);
        w16(&mut t, 3);
        w32(&mut t, 1);
        w16(&mut t, o);
        w16(&mut t, 0);
        w32(&mut t, 0);
        t
    }

    fn jpeg(o: u16) -> Vec<u8> {
        let mut exif = b"Exif\0\0".to_vec();
        exif.extend(tiff(o, false));
        let mut b = vec![0xFF, 0xD8, 0xFF, 0xE0, 0, 4, 0, 0, 0xFF, 0xE1];
        b.extend(((exif.len() + 2) as u16).to_be_bytes());
        b.extend(exif);
        b.extend([0xFF, 0xDA, 0, 2, 0xFF, 0xD9]);
        b
    }

    fn webp(o: u16) -> Vec<u8> {
        let t = tiff(o, true);
        let mut chunks = b"VP8X".to_vec();
        chunks.extend(10u32.to_le_bytes());
        chunks.extend([8, 0, 0, 0, 0, 0, 0, 0, 0, 0]);
        chunks.extend(b"EXIF");
        chunks.extend((t.len() as u32).to_le_bytes());
        chunks.extend(&t);
        if t.len() % 2 == 1 {
            chunks.push(0);
        }
        let mut b = b"RIFF".to_vec();
        b.extend(((chunks.len() + 4) as u32).to_le_bytes());
        b.extend(b"WEBP");
        b.extend(chunks);
        b
    }

    fn png(o: u16) -> Vec<u8> {
        let t = tiff(o, false);
        let mut b = super::super::codec::PNG_SIGNATURE.to_vec();
        b.extend(13u32.to_be_bytes());
        b.extend(b"IHDR");
        b.extend([0; 13]);
        b.extend([0; 4]);
        b.extend((t.len() as u32).to_be_bytes());
        b.extend(b"eXIf");
        b.extend(&t);
        b.extend([0; 4]);
        b.extend(0u32.to_be_bytes());
        b.extend(b"IEND");
        b.extend([0; 4]);
        b
    }

    fn boxed(kind: &[u8; 4], content: &[u8]) -> Vec<u8> {
        let mut b = ((content.len() + 8) as u32).to_be_bytes().to_vec();
        b.extend(kind);
        b.extend(content);
        b
    }

    fn full(kind: &[u8; 4], version: u8, content: &[u8]) -> Vec<u8> {
        let mut c = vec![version, 0, 0, 0];
        c.extend(content);
        boxed(kind, &c)
    }

    /// A HEIF of item 1 (the picture) and, with `exif`, item 2 (its EXIF), `irot`/`imir` on item 1 if given.
    fn heif(exif: Option<u16>, irot: Option<u8>, imir: Option<u8>) -> Vec<u8> {
        let ftyp = boxed(b"ftyp", b"heic\0\0\0\0mif1heic");
        let pitm = full(b"pitm", 0, &1u16.to_be_bytes());
        let mut infes = Vec::new();
        let mut c = 1u16.to_be_bytes().to_vec();
        c.extend([0, 0]);
        c.extend(b"hvc1");
        infes.extend(full(b"infe", 2, &c));
        if exif.is_some() {
            let mut c = 2u16.to_be_bytes().to_vec();
            c.extend([0, 0]);
            c.extend(b"Exif");
            infes.extend(full(b"infe", 2, &c));
        }
        let mut iinf_content = (if exif.is_some() { 2u16 } else { 1u16 }).to_be_bytes().to_vec();
        iinf_content.extend(infes);
        let iinf = full(b"iinf", 0, &iinf_content);
        let mut props = Vec::new();
        if let Some(r) = irot {
            props.extend(boxed(b"irot", &[r]));
        }
        if let Some(m) = imir {
            props.extend(boxed(b"imir", &[m]));
        }
        let ipco = boxed(b"ipco", &props);
        let mut ipma_content = 1u32.to_be_bytes().to_vec();
        ipma_content.extend(1u16.to_be_bytes());
        let count = [irot, imir.map(|_| 0)].iter().filter(|p| p.is_some()).count();
        ipma_content.push(count as u8);
        for i in 1..=count {
            ipma_content.push(0x80 | i as u8);
        }
        let ipma = full(b"ipma", 0, &ipma_content);
        let mut iprp_content = ipco;
        iprp_content.extend(ipma);
        let iprp = boxed(b"iprp", &iprp_content);
        let exif_data = exif.map(|o| {
            let mut d = 6u32.to_be_bytes().to_vec();
            d.extend(b"Exif\0\0");
            d.extend(tiff(o, false));
            d
        });
        // iloc v0, offset/length 4 bytes, no base: offsets filled once the layout is known.
        let iloc_for = |offset: u32, len: u32| {
            let mut c = vec![0x44, 0x00];
            c.extend(1u16.to_be_bytes());
            c.extend(2u16.to_be_bytes());
            c.extend(0u16.to_be_bytes());
            c.extend(1u16.to_be_bytes());
            c.extend(offset.to_be_bytes());
            c.extend(len.to_be_bytes());
            full(b"iloc", 0, &c)
        };
        let meta_for = |iloc: &[u8]| {
            let mut c = boxed(b"hdlr", &[0; 24]);
            c.extend(&pitm);
            c.extend(&iinf);
            c.extend(iloc);
            c.extend(&iprp);
            full(b"meta", 0, &c)
        };
        let len = exif_data.as_ref().map_or(0, |d| d.len() as u32);
        let probe = meta_for(&iloc_for(0, len));
        let offset = (ftyp.len() + probe.len() + 8) as u32;
        let mut b = ftyp;
        b.extend(meta_for(&iloc_for(offset, len)));
        b.extend(boxed(b"mdat", exif_data.as_deref().unwrap_or(&[])));
        b
    }

    #[test]
    fn each_format_tells_its_orientation_as_the_policy_reads_it() {
        use ExifOrientationPolicy::*;
        for o in 1..=8 {
            assert_eq!(exif_orientation(&jpeg(o), RespectPerformant), ExifOrientation(o));
            assert_eq!(exif_orientation(&webp(o), RespectPerformant), ExifOrientation(o));
            assert_eq!(exif_orientation(&heif(Some(o), None, None), RespectPerformant), ExifOrientation(o));
            assert_eq!(exif_orientation(&png(o), RespectAll), ExifOrientation(o));
            assert_eq!(exif_orientation(&png(o), RespectPerformant), ExifOrientation::NORMAL);
            assert_eq!(exif_orientation(&jpeg(o), Ignore), ExifOrientation::NORMAL);
        }
        let little = {
            let mut exif = b"Exif\0\0".to_vec();
            exif.extend(tiff(6, true));
            let mut b = vec![0xFF, 0xD8, 0xFF, 0xE1];
            b.extend(((exif.len() + 2) as u16).to_be_bytes());
            b.extend(exif);
            b
        };
        assert_eq!(exif_orientation(&little, RespectAll), ExifOrientation(6));
        assert_eq!(exif_orientation(&jpeg(9), RespectAll), ExifOrientation::NORMAL, "out of range");
        assert_eq!(exif_orientation(b"\xFF\xD8\xFF\xDA", RespectAll), ExifOrientation::NORMAL);
        assert_eq!(exif_orientation(b"not an image at all", RespectAll), ExifOrientation::NORMAL);
    }

    #[test]
    fn a_heifs_irot_and_imir_come_before_its_exif() {
        let p = ExifOrientationPolicy::RespectPerformant;
        assert_eq!(exif_orientation(&heif(Some(6), Some(1), None), p), ExifOrientation(8));
        assert_eq!(exif_orientation(&heif(None, Some(3), None), p), ExifOrientation(6));
        assert_eq!(exif_orientation(&heif(None, Some(2), None), p), ExifOrientation(3));
        assert_eq!(exif_orientation(&heif(None, None, Some(1)), p), ExifOrientation(2));
        assert_eq!(exif_orientation(&heif(None, None, Some(0)), p), ExifOrientation(4));
        assert_eq!(exif_orientation(&heif(None, None, None), p), ExifOrientation::NORMAL);
    }

    #[test]
    fn truncated_files_have_none() {
        for b in [jpeg(6), webp(6), png(6), heif(Some(6), Some(1), Some(1))] {
            for n in 0..b.len() {
                let _ = exif_orientation(&b[..n], ExifOrientationPolicy::RespectAll);
            }
        }
    }

    /// A 3 x 2 image of numbered pixels: 1 2 3 / 4 5 6.
    fn numbered() -> RgbaImage {
        RgbaImage { width: 3, height: 2, rgba: (1..=6u8).flat_map(|n| [n, 0, 0, 255]).collect() }
    }

    fn rows(i: &RgbaImage) -> Vec<Vec<u8>> {
        i.rgba.chunks(i.width as usize * 4).map(|r| r.chunks(4).map(|p| p[0]).collect()).collect()
    }

    #[test]
    fn the_pixels_are_turned_and_mirrored_upright() {
        let cases: [(u16, Vec<Vec<u8>>); 8] = [
            (1, vec![vec![1, 2, 3], vec![4, 5, 6]]),
            (2, vec![vec![3, 2, 1], vec![6, 5, 4]]),
            (3, vec![vec![6, 5, 4], vec![3, 2, 1]]),
            (4, vec![vec![4, 5, 6], vec![1, 2, 3]]),
            (5, vec![vec![1, 4], vec![2, 5], vec![3, 6]]),
            (6, vec![vec![4, 1], vec![5, 2], vec![6, 3]]),
            (7, vec![vec![6, 3], vec![5, 2], vec![4, 1]]),
            (8, vec![vec![3, 6], vec![2, 5], vec![1, 4]]),
        ];
        for (o, want) in cases {
            let shown = apply_exif_orientation(numbered(), ExifOrientation(o));
            assert_eq!(rows(&shown), want, "orientation {o}");
            assert_eq!((shown.width, shown.height), ExifOrientation(o).shown_size(3, 2));
        }
    }
}
