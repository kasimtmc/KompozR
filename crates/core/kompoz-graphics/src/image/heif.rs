//! A HEIF's (or AVIF's) thumbnail in the place of its picture, for a platform's decoder asked for a size the thumbnail
//! has (stage 19): cameras store one beside the picture (an iPhone's HEIC: 320 x 240 beside its 12 MP, its grid of 48
//! tiles), and a decoder decodes what the file's `pitm` box names as its primary item — the thumbnail, once that names
//! it and the thumbnail is no longer said to be one (its `thmb` reference renamed `kzth`, a type readers pass over:
//! libheif won't take a thumbnail for the primary item). KompozR decodes neither HEVC nor AV1 stills itself: this only
//! says what the platform's decoder is to decode.

use super::exif::{be16, be32, child, iso_children};
use super::sample::{ImageRequestSize, image_covers};

/// A HEIF file made to show its thumbnail ([`heif_thumbnail`]).
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct HeifThumbnail {
    /// The file, its `pitm` box naming the thumbnail, its reference to the picture renamed (its other bytes the
    /// file's).
    pub file: Vec<u8>,
    /// The thumbnail's width and height, as stored (its `irot` and `imir` not applied).
    pub width: i32,
    pub height: i32,
    /// The picture's own, as stored.
    pub full_width: i32,
    pub full_height: i32,
}

/// A HEIF's (or AVIF's) smallest thumbnail at least as big as `size` asks (its box as stored: the picture's
/// transformations not applied), the picture's shape (within a pixel each way), as a file whose primary item it is;
/// none if it has none such, if `size` asks for the whole picture, or for another file. The thumbnail's orientation
/// is the picture's (cameras write the same `irot` to both); its EXIF item stays the picture's.
pub fn heif_thumbnail(bytes: &[u8], size: ImageRequestSize) -> Option<HeifThumbnail> {
    if size.any() || bytes.len() < 12 || &bytes[4..8] != b"ftyp" {
        return None;
    }
    let top = iso_children(bytes, 0, bytes.len());
    let (meta_start, meta_end) = child(&top, b"meta")?;
    let meta = iso_children(bytes, meta_start + 4, meta_end); // (a full box: version and flags first)
    let (pitm, _) = child(&meta, b"pitm")?;
    let wide = *bytes.get(pitm)? != 0;
    let primary = if wide { be32(bytes, pitm + 4)? } else { be16(bytes, pitm + 4)?.into() };
    let (full_width, full_height) = spatial_extent(bytes, &meta, primary)?;
    let mut best: Option<(u32, usize, i32, i32)> = None;
    for (thumbnail, reference) in thumbnails_of(bytes, &meta, primary) {
        let Some((w, h)) = spatial_extent(bytes, &meta, thumbnail) else { continue };
        // (its shape the picture's: each side the picture's scaled by the other side's factor, within a pixel)
        let same_shape =
            (w as i64 * full_height as i64 - h as i64 * full_width as i64).abs() <= full_width.max(full_height) as i64;
        let smaller = w < full_width && h < full_height;
        let fits = wide || thumbnail <= u16::MAX as u32;
        if same_shape && smaller && fits && image_covers(w, h, size) && best.is_none_or(|(_, _, bw, _)| w < bw) {
            best = Some((thumbnail, reference, w, h));
        }
    }
    let (thumbnail, reference, width, height) = best?;
    let mut file = bytes.to_vec();
    file[reference - 4..reference].copy_from_slice(b"kzth");
    if wide {
        file[pitm + 4..pitm + 8].copy_from_slice(&thumbnail.to_be_bytes());
    } else {
        file[pitm + 4..pitm + 6].copy_from_slice(&(thumbnail as u16).to_be_bytes());
    }
    Some(HeifThumbnail { file, width, height, full_width, full_height })
}

/// The items `iref`'s `thmb` references say are thumbnails of `item`, and where each reference's box's contents start.
fn thumbnails_of(b: &[u8], meta: &[([u8; 4], usize, usize)], item: u32) -> Vec<(u32, usize)> {
    let mut out = Vec::new();
    let Some((iref_start, iref_end)) = child(meta, b"iref") else { return out };
    let wide = b.get(iref_start).is_some_and(|&v| v != 0);
    let id = |at: usize| if wide { be32(b, at) } else { be16(b, at).map(u32::from) };
    let id_len = if wide { 4 } else { 2 };
    for (kind, start, end) in iso_children(b, iref_start + 4, iref_end) {
        // (its type the 4 bytes before its contents: a box of a 32-bit size)
        if &kind != b"thmb" || b.get(start - 4..start) != Some(b"thmb") {
            continue;
        }
        let (Some(from), Some(count)) = (id(start), be16(b, start + id_len)) else { continue };
        let mut to = (0..count as usize).map(|i| start + id_len + 2 + i * id_len).take_while(|&at| at + id_len <= end);
        if to.any(|at| id(at) == Some(item)) {
            out.push((from, start));
        }
    }
    out
}

/// An item's `ispe` (its width and height as stored); none if it has none.
pub(super) fn spatial_extent(b: &[u8], meta: &[([u8; 4], usize, usize)], item: u32) -> Option<(i32, i32)> {
    let (iprp_start, iprp_end) = child(meta, b"iprp")?;
    let iprp = iso_children(b, iprp_start, iprp_end);
    let (ipco_start, ipco_end) = child(&iprp, b"ipco")?;
    let properties = iso_children(b, ipco_start, ipco_end);
    let (ipma_start, ipma_end) = child(&iprp, b"ipma")?;
    let version = *b.get(ipma_start)?;
    let flags = be32(b, ipma_start)? & 0xFF_FFFF;
    let count = be32(b, ipma_start + 4)?;
    let mut at = ipma_start + 8;
    for _ in 0..count.min(65536) {
        if at >= ipma_end {
            break;
        }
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
            if let Some(&(kind, start, _)) = properties.get(index - 1)
                && &kind == b"ispe"
            {
                // (a full box: version and flags, then the width and height)
                let (w, h) = (be32(b, start + 4)?, be32(b, start + 8)?);
                return (w > 0 && h > 0 && w <= i32::MAX as u32 && h <= i32::MAX as u32)
                    .then_some((w as i32, h as i32));
            }
        }
        if id == item {
            break;
        }
    }
    None
}
