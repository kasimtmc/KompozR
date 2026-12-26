//! Gain maps (Ultra HDR): a JPEG whose picture is SDR, with a second, smaller picture in the file saying how much
//! brighter each part of it is on an HDR display. Found by the file's multi-picture directory (MPF) or its XMP
//! container, read by its metadata: ISO 21496-1's, else Adobe's (XMP `hdrgm` 1.0, Android's Ultra HDR). Read here, its
//! picture and its numbers, and written (both ways of finding it, both metadata, as Android's libultrahdr writes them);
//! applied by the renderer.

use super::bitmap::ImageBitmap;
use super::codec::{guarded, is_jpeg};
use super::colors::ImageColors;
use super::icc::{jpeg_colors, jpeg_segments, profile_of, profile_segments};
use super::sample::MAX_IMAGE_DIMENSION;
use crate::colorimetry::{Matrix3, invert, mul};
use crate::colorspace::{ColorSpaces, Rgb};
use std::fmt;

/// What makes an SDR picture HDR (Android's `Gainmap`): for each channel, the picture's linear light `sdr` becomes
/// `(sdr + epsilon_sdr) * ratio_min^(1 - g) * ratio_max^g - epsilon_hdr`, where `g` is what its contents hold there to
/// the power of `1 / gamma`; all of it on a display showing at least `display_ratio_for_full_hdr` times SDR white, none
/// of it at `min_display_ratio_for_hdr_transition` or less, part of it (by their logarithms) in between.
///
/// Its contents are a picture of their own, of any size, stretched over the one they are for: what crops, turns or warps
/// a photo does the same to them.
#[derive(Clone, PartialEq, Debug)]
pub struct Gainmap {
    /// The gains as they are stored, 0..255 (all three the same in a map of one channel): numbers, not colors.
    pub gainmap_contents: ImageBitmap,
    /// What a gain of 0 and one of 255 multiply the light by.
    pub ratio_min: [f32; 3],
    pub ratio_max: [f32; 3],
    pub gamma: [f32; 3],
    pub epsilon_sdr: [f32; 3],
    pub epsilon_hdr: [f32; 3],
    pub min_display_ratio_for_hdr_transition: f32,
    pub display_ratio_for_full_hdr: f32,
    /// The color space whose primaries the gains are for, where not the picture's own.
    pub alternative_image_primaries: Option<GainmapPrimaries>,
}

/// A color space kept for its primaries ([`Gainmap::alternative_image_primaries`]).
#[derive(Clone)]
pub struct GainmapPrimaries(pub std::sync::Arc<Rgb>);

impl PartialEq for GainmapPrimaries {
    fn eq(&self, o: &GainmapPrimaries) -> bool {
        self.0.primaries() == o.0.primaries() && self.0.white_point() == o.0.white_point()
    }
}

impl fmt::Debug for GainmapPrimaries {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        write!(f, "GainmapPrimaries({:?})", self.0.primaries())
    }
}

impl Gainmap {
    /// Of these gains, as Android's: ratios of 1 to 2, no gamma or offsets, all of it from twice SDR white up.
    pub fn new(gainmap_contents: ImageBitmap) -> Gainmap {
        Gainmap {
            gainmap_contents,
            ratio_min: [1.0; 3],
            ratio_max: [2.0; 3],
            gamma: [1.0; 3],
            epsilon_sdr: [0.0; 3],
            epsilon_hdr: [0.0; 3],
            min_display_ratio_for_hdr_transition: 1.0,
            display_ratio_for_full_hdr: 2.0,
            alternative_image_primaries: None,
        }
    }

    /// The same numbers for other contents (Android's `Gainmap(gainmap, newContents)`): the map cropped, turned or
    /// warped as its photo was.
    pub fn with_gainmap_contents(self, gainmap_contents: ImageBitmap) -> Gainmap {
        Gainmap { gainmap_contents, ..self }
    }

    /// For renderers: how much of it is applied (0..1) on a display showing `headroom` times SDR white now; 0 for one
    /// whose numbers say nothing.
    #[doc(hidden)]
    pub fn weight(&self, headroom: f32) -> f32 {
        let (low, high) = (self.min_display_ratio_for_hdr_transition, self.display_ratio_for_full_hdr);
        if !self.valid() || headroom <= 1.0 {
            return 0.0;
        }
        ((headroom.log2() - low.log2()) / (high.log2() - low.log2())).clamp(0.0, 1.0)
    }

    /// For renderers: a picture's linear light in `colors` (none: sRGB's) to the primaries the gains are for, and from
    /// those to sRGB's.
    #[doc(hidden)]
    pub fn color_matrices(&self, colors: Option<ImageColors>) -> [Matrix3; 2] {
        const SRGB: Matrix3 = [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]];
        let own = colors.map_or(SRGB, |c| c.to_srgb);
        match &self.alternative_image_primaries {
            None => [SRGB, own],
            Some(p) => {
                let gains = ImageColors::of_primaries(&p.0).map_or(SRGB, |c| c.to_srgb);
                [mul(&invert(&gains), &own), gains]
            }
        }
    }

    /// Whether its gains differ between channels.
    pub(super) fn of_colors(&self) -> bool {
        let numbers = [self.ratio_min, self.ratio_max, self.gamma, self.epsilon_sdr, self.epsilon_hdr];
        numbers.iter().any(|[r, g, b]| r != g || g != b) || !is_gray(&self.gainmap_contents.pixels())
    }

    /// Numbers a picture can be made of: ratios within 2^±16, a gamma, a display's range above SDR.
    fn valid(&self) -> bool {
        let ratio = |v: &f32| (1.5e-5..=65536.0).contains(v);
        self.ratio_min.iter().chain(&self.ratio_max).all(ratio)
            && self.gamma.iter().all(|g| (0.01..=100.0).contains(g))
            && self.epsilon_sdr.iter().chain(&self.epsilon_hdr).all(|e| e.abs() <= 1.0)
            && ratio(&self.min_display_ratio_for_hdr_transition)
            && ratio(&self.display_ratio_for_full_hdr)
            && self.display_ratio_for_full_hdr > self.min_display_ratio_for_hdr_transition
            && self.display_ratio_for_full_hdr > 1.0
    }
}

/// Its properties as Android's getters (`getGainmapContents`, …): what Kotlin's `it.gainmapContents` reads.
impl Gainmap {
    pub fn gainmap_contents(&self) -> ImageBitmap {
        self.gainmap_contents.clone()
    }
    pub fn ratio_min(&self) -> [f32; 3] {
        self.ratio_min
    }
    pub fn ratio_max(&self) -> [f32; 3] {
        self.ratio_max
    }
    pub fn gamma(&self) -> [f32; 3] {
        self.gamma
    }
    pub fn epsilon_sdr(&self) -> [f32; 3] {
        self.epsilon_sdr
    }
    pub fn epsilon_hdr(&self) -> [f32; 3] {
        self.epsilon_hdr
    }
    pub fn min_display_ratio_for_hdr_transition(&self) -> f32 {
        self.min_display_ratio_for_hdr_transition
    }
    pub fn display_ratio_for_full_hdr(&self) -> f32 {
        self.display_ratio_for_full_hdr
    }
    pub fn alternative_image_primaries(&self) -> Option<GainmapPrimaries> {
        self.alternative_image_primaries.clone()
    }
}

/// [`Gainmap::new`] as Kotlin writes it: `Gainmap(contents)`.
#[allow(non_snake_case)]
pub fn Gainmap(gainmap_contents: ImageBitmap) -> Gainmap {
    Gainmap::new(gainmap_contents)
}

impl GainmapPrimaries {
    /// Those of a picture's colors (none: sRGB).
    pub(super) fn of(colors: Option<ImageColors>) -> GainmapPrimaries {
        let space = match colors.map(|c| c.color_space()) {
            Some(Ok(space)) => space.clone(),
            Some(Err(own)) => *own,
            None => ColorSpaces::Srgb.clone(),
        };
        GainmapPrimaries(std::sync::Arc::new(space))
    }
}

/// A gain map's numbers as files hold them: logarithms to the base 2.
#[derive(Clone, Copy, PartialEq, Debug)]
struct Metadata {
    min: [f32; 3],
    max: [f32; 3],
    gamma: [f32; 3],
    base_offset: [f32; 3],
    alternate_offset: [f32; 3],
    base_headroom: f32,
    alternate_headroom: f32,
    /// Its gains are for the picture's own primaries (else for the gain map's profile's).
    base_primaries: bool,
}

const ISO: &[u8] = b"urn:iso:std:iso:ts:21496:-1\0";
const XMP: &[u8] = b"http://ns.adobe.com/xap/1.0/\0";

/// The whole gain map of an image file (a JPEG's), as it is stored: not turned by the file's EXIF orientation, not
/// scaled down. None where it has none that brightens its picture (or the picture itself is the HDR one).
pub fn decode_gainmap(bytes: &[u8]) -> Option<Gainmap> {
    let found = FoundGainmap::of(bytes)?;
    let image = found.decode(1)?;
    found.gainmap(image.into_bitmap()?)
}

/// A gain map in a file, not decoded yet.
pub(super) struct FoundGainmap<'a> {
    /// Its JPEG.
    bytes: &'a [u8],
    metadata: Metadata,
}

impl<'a> FoundGainmap<'a> {
    /// The first picture after a JPEG's own that says it is its gain map.
    pub(super) fn of(file: &'a [u8]) -> Option<FoundGainmap<'a>> {
        if !is_jpeg(file) {
            return None;
        }
        let (width, height) = frame_size(file)?;
        let places = mpf_pictures(file).into_iter().chain(container_gainmap(file));
        places.filter_map(|(at, size)| file.get(at..at.checked_add(size)?)).find_map(|bytes| {
            let metadata = iso_metadata(bytes).or_else(|| xmp_metadata(xmp(bytes)?))?;
            let (w, h) = frame_size(bytes)?;
            fits((w, h), (width, height)).then_some(FoundGainmap { bytes, metadata })
        })
    }

    /// Its picture, 1/`sample` the size (to 1/8 as it is decoded, then averaged as its rows come).
    pub(super) fn decode(&self, sample: i32) -> Option<super::codec::RgbaImage> {
        let by_dct = sample.clamp(1, 8) as usize;
        let then = (sample.max(1) as usize / by_dct).max(1);
        guarded(|| super::jpeg::decode_jpeg(self.bytes, |_, _| (by_dct, then)))
    }

    /// As the gain map of `contents`, its picture decoded; none where it can't be one.
    pub(super) fn gainmap(&self, contents: ImageBitmap) -> Option<Gainmap> {
        let m = &self.metadata;
        // (Without a profile that says which: the picture's own.)
        let said = if m.base_primaries { None } else { jpeg_colors(self.bytes) };
        let alternative = said.map(|said| GainmapPrimaries::of(said.conversion(256).1));
        let gainmap = Gainmap {
            gainmap_contents: contents,
            ratio_min: m.min.map(f32::exp2),
            ratio_max: m.max.map(f32::exp2),
            gamma: m.gamma,
            epsilon_sdr: m.base_offset,
            epsilon_hdr: m.alternate_offset,
            min_display_ratio_for_hdr_transition: m.base_headroom.exp2(),
            display_ratio_for_full_hdr: m.alternate_headroom.exp2(),
            alternative_image_primaries: alternative,
        };
        gainmap.valid().then_some(gainmap)
    }
}

/// Whether a gain map of this size is one for a picture of that: no bigger than it, or than a picture to show is (a
/// photo scaled down can keep its whole map), so that a small file's hostile one costs no more than a photo.
fn fits((w, h): (i32, i32), (width, height): (i32, i32)) -> bool {
    w <= width.max(MAX_IMAGE_DIMENSION) && h <= height.max(MAX_IMAGE_DIMENSION)
}

/// Whether RGBA pixels are all gray.
pub(super) fn is_gray(rgba: &[u8]) -> bool {
    rgba.as_chunks::<4>().0.iter().all(|[r, g, b, _]| r == g && g == b)
}

// ---- Writing -------------------------------------------------------------------------------------------------------

/// What goes into an Ultra HDR JPEG besides its picture.
pub(super) struct WrittenGainmap {
    /// Its XMP segment's content (APP1): `hdrgm`'s version and the container's directory.
    pub xmp: Vec<u8>,
    /// Its ISO 21496-1 segment's (APP2): the versions alone, saying that there is a gain map.
    pub iso: Vec<u8>,
    /// The gain map's own JPEG, which follows the picture's.
    pub jpeg: Vec<u8>,
}

impl WrittenGainmap {
    /// `map` for a picture of `size`, its contents written at `quality`; none for one no reader would take: numbers
    /// out of range, HDR from below SDR white, a maximum below its minimum, contents too big.
    pub(super) fn of(map: &Gainmap, size: (i32, i32), quality: i32) -> Option<WrittenGainmap> {
        let contents = &map.gainmap_contents;
        let ordered = map.ratio_min.iter().zip(&map.ratio_max).all(|(min, max)| min <= max);
        if !map.valid()
            || !ordered
            || map.min_display_ratio_for_hdr_transition < 1.0
            || !fits((contents.width(), contents.height()), size)
        {
            return None;
        }
        let metadata = Metadata {
            min: map.ratio_min.map(f32::log2),
            max: map.ratio_max.map(f32::log2),
            gamma: map.gamma,
            base_offset: map.epsilon_sdr,
            alternate_offset: map.epsilon_hdr,
            base_headroom: map.min_display_ratio_for_hdr_transition.log2(),
            alternate_headroom: map.display_ratio_for_full_hdr.log2(),
            base_primaries: map.alternative_image_primaries.is_none(),
        };
        let mut segments = vec![(0xE1, metadata.xmp()), (0xE2, metadata.iso())];
        if let Some(p) = &map.alternative_image_primaries {
            let profile = profile_of(ImageColors::of_primaries(&p.0));
            segments.extend(profile_segments(&profile)?.into_iter().map(|s| (0xE2, s)));
        }
        let rgba = contents.pixels();
        let jpeg = super::jpeg_encoder::encode_gains(contents.width(), contents.height(), &rgba, quality, segments)?;
        let directory = format!(
            r#"
   <Container:Directory>
    <rdf:Seq>
     <rdf:li rdf:parseType="Resource">
      <Container:Item Item:Semantic="Primary" Item:Mime="image/jpeg"/>
     </rdf:li>
     <rdf:li rdf:parseType="Resource">
      <Container:Item Item:Semantic="GainMap" Item:Mime="image/jpeg" Item:Length="{}"/>
     </rdf:li>
    </rdf:Seq>
   </Container:Directory>"#,
            jpeg.len()
        );
        let namespaces = r#"
    xmlns:Container="http://ns.google.com/photos/1.0/container/"
    xmlns:Item="http://ns.google.com/photos/1.0/container/item/""#;
        Some(WrittenGainmap { xmp: packet(namespaces, &directory), iso: [ISO, &[0; 4]].concat(), jpeg })
    }
}

/// An XMP segment's content: one description with `hdrgm`'s version, these attributes and these elements.
fn packet(attributes: &str, elements: &str) -> Vec<u8> {
    let text = format!(
        r#"<x:xmpmeta xmlns:x="adobe:ns:meta/">
 <rdf:RDF xmlns:rdf="http://www.w3.org/1999/02/22-rdf-syntax-ns#">
  <rdf:Description rdf:about=""
    xmlns:hdrgm="http://ns.adobe.com/hdr-gain-map/1.0/"{attributes}
    hdrgm:Version="1.0">{elements}
  </rdf:Description>
 </rdf:RDF>
</x:xmpmeta>"#
    );
    [XMP, text.as_bytes()].concat()
}

impl Metadata {
    /// Each channel's numbers, where they aren't one for all: the minimum, the maximum, the gamma, the offsets.
    fn channels(&self) -> [[f32; 3]; 5] {
        [self.min, self.max, self.gamma, self.base_offset, self.alternate_offset]
    }

    /// Adobe's: the gain map's XMP segment's content.
    fn xmp(&self) -> Vec<u8> {
        let (mut attributes, mut elements) = (String::new(), String::new());
        for (name, [r, g, b]) in
            ["GainMapMin", "GainMapMax", "Gamma", "OffsetSDR", "OffsetHDR"].iter().zip(self.channels())
        {
            if r == g && g == b {
                attributes += &format!("\n    hdrgm:{name}=\"{r}\"");
            } else {
                let items = format!("<rdf:li>{r}</rdf:li><rdf:li>{g}</rdf:li><rdf:li>{b}</rdf:li>");
                elements += &format!("\n   <hdrgm:{name}><rdf:Seq>{items}</rdf:Seq></hdrgm:{name}>");
            }
        }
        let (low, high) = (self.base_headroom, self.alternate_headroom);
        attributes += &format!("\n    hdrgm:HDRCapacityMin=\"{low}\"\n    hdrgm:HDRCapacityMax=\"{high}\"");
        attributes += "\n    hdrgm:BaseRenditionIsHDR=\"False\"";
        packet(&attributes, &elements)
    }

    /// ISO 21496-1's: the gain map's APP2 segment's content.
    fn iso(&self) -> Vec<u8> {
        let one = self.channels().iter().all(|[r, g, b]| r == g && g == b);
        let flags = if one { 0 } else { 0x80 } | if self.base_primaries { 0x40 } else { 0 };
        // (the least version that reads it and the writer's: 0)
        let mut out = [ISO, &[0, 0, 0, 0, flags]].concat();
        let mut put = |v: f32| fraction(v).iter().for_each(|w| out.extend(w.to_be_bytes()));
        put(self.base_headroom);
        put(self.alternate_headroom);
        for c in 0..if one { 1 } else { 3 } {
            self.channels().iter().for_each(|values| put(values[c]));
        }
        out
    }
}

/// A number (of less than 2^31) as a numerator and a denominator, a power of 2: itself down to 2^-5, smaller ones to
/// 2^-29.
fn fraction(v: f32) -> [i32; 2] {
    let (v, mut bits) = (v as f64, 28);
    while bits > 0 && (v * (1i64 << bits) as f64).abs() > i32::MAX as f64 {
        bits -= 1;
    }
    let n = (v * (1i64 << bits) as f64).round() as i32;
    let shared = n.trailing_zeros().min(bits);
    [n >> shared, 1 << (bits - shared)]
}

/// The multi-picture directory (CIPA DC-007) of a file of two JPEGs: its APP2 segment's content, of one length whatever
/// the numbers. `first`: the first one's length, `second`: the other's place, counted from the TIFF structure (4 bytes
/// into this), and its length.
pub(super) fn mpf_segment(first: u32, second: (u32, u32)) -> Vec<u8> {
    let mut s = b"MPF\0MM\0\x2a\0\0\0\x08\0\x03".to_vec();
    s.extend(b"\xb0\0\0\x07\0\0\0\x040100"); // (the version)
    s.extend(b"\xb0\x01\0\x04\0\0\0\x01\0\0\0\x02"); // (how many pictures)
    s.extend(b"\xb0\x02\0\x07\0\0\0\x20\0\0\0\x32"); // (their entries: 32 bytes, 50 in)
    s.extend([0; 4]); // (no other directory)
    // Each one's attributes (the first: the primary picture; both JPEGs), length and place, no dependent ones.
    for [attributes, length, at] in [[0x03_0000, first, 0], [0, second.1, second.0]] {
        [attributes, length, at, 0].iter().for_each(|v| s.extend(v.to_be_bytes()));
    }
    s
}

// ---- Reading -------------------------------------------------------------------------------------------------------

/// A JPEG's size, by its frame header.
fn frame_size(b: &[u8]) -> Option<(i32, i32)> {
    if !is_jpeg(b) {
        return None;
    }
    let (_, frame) =
        jpeg_segments(b).find(|(m, _)| matches!(m, 0xC0..=0xC3 | 0xC5..=0xC7 | 0xC9..=0xCB | 0xCD..=0xCF))?;
    let side = |i: usize| Some(u16::from_be_bytes([*frame.get(i)?, *frame.get(i + 1)?]) as i32);
    Some((side(3)?, side(1)?))
}

/// A JPEG's XMP packet.
fn xmp(b: &[u8]) -> Option<&str> {
    let packet = jpeg_segments(b).find_map(|(m, s)| if m == 0xE1 { s.strip_prefix(XMP) } else { None })?;
    // (what isn't UTF-8 at its end, if any, left out)
    Some(std::str::from_utf8(packet).unwrap_or_else(|e| std::str::from_utf8(&packet[..e.valid_up_to()]).unwrap_or("")))
}

/// Where the pictures after the first are, by the file's multi-picture directory (CIPA DC-007: an APP2 segment holding
/// a TIFF structure, the pictures' places counted from it).
fn mpf_pictures(file: &[u8]) -> Vec<(usize, usize)> {
    let Some(tiff) = jpeg_segments(file).find_map(|(m, s)| if m == 0xE2 { s.strip_prefix(b"MPF\0") } else { None })
    else {
        return Vec::new();
    };
    let start = tiff.as_ptr() as usize - file.as_ptr() as usize;
    read_mpf(tiff, start).unwrap_or_default()
}

fn read_mpf(tiff: &[u8], start: usize) -> Option<Vec<(usize, usize)>> {
    let little = match tiff.get(..4)? {
        b"II\x2a\0" => true,
        b"MM\0\x2a" => false,
        _ => return None,
    };
    let u32_at = |at: usize| -> Option<u32> {
        let b: [u8; 4] = tiff.get(at..at.checked_add(4)?)?.try_into().ok()?;
        Some(if little { u32::from_le_bytes(b) } else { u32::from_be_bytes(b) })
    };
    let u16_at = |at: usize| -> Option<u16> {
        let b: [u8; 2] = tiff.get(at..at.checked_add(2)?)?.try_into().ok()?;
        Some(if little { u16::from_le_bytes(b) } else { u16::from_be_bytes(b) })
    };
    let ifd = u32_at(4)? as usize;
    for i in 0..u16_at(ifd)?.min(64) as usize {
        let entry = ifd.checked_add(2 + i * 12)?;
        // (the MP entries: 16 bytes a picture)
        if u16_at(entry)? == 0xB002 {
            let (bytes, at) = (u32_at(entry + 4)? as usize, u32_at(entry + 8)? as usize);
            let pictures = (1..(bytes / 16).min(64)).map_while(|i| {
                let e = at.checked_add(i * 16)?;
                Some((start.checked_add(u32_at(e + 8)? as usize)?, u32_at(e + 4)? as usize))
            });
            return Some(pictures.collect());
        }
    }
    None
}

/// Where the gain map is by the file's XMP container (Android's Ultra HDR format: the items after the picture one after
/// another, each with its length): counted from the file's end, so that a picture written anew with other metadata,
/// its MPF's places stale, still has it.
fn container_gainmap(file: &[u8]) -> Option<(usize, usize)> {
    let packet = xmp(file)?;
    let mut from_end = 0usize;
    let mut items = packet.split("Container:Item").filter(|i| i.contains("Item:Semantic")).collect::<Vec<_>>();
    if items.len() > 64 {
        return None;
    }
    while let Some(item) = items.pop() {
        let of = |name: &str| attribute(item, name);
        let length = of("Item:Length").and_then(|v| v.trim().parse::<usize>().ok()).unwrap_or(0);
        from_end = from_end.checked_add(length)?;
        if of("Item:Semantic") == Some("GainMap") {
            return Some((file.len().checked_sub(from_end)?, length));
        }
    }
    None
}

/// The value of attribute `name` in `text`.
fn attribute<'a>(text: &'a str, name: &str) -> Option<&'a str> {
    let mut rest = text;
    loop {
        let at = rest.find(name)?;
        let after = rest[at + name.len()..].trim_start();
        rest = &rest[at + name.len()..];
        let Some(value) = after.strip_prefix('=') else { continue };
        let value = value.trim_start();
        let quote = value.chars().next().filter(|c| matches!(c, '"' | '\''))?;
        return value[1..].split(quote).next();
    }
}

/// A property of a gain map's XMP: an attribute, or an element with its text or its list of items.
fn property<'a>(packet: &'a str, name: &str) -> Option<Vec<&'a str>> {
    if let Some(value) = attribute(packet, name) {
        return Some(vec![value]);
    }
    let (_, rest) = packet.split_once(&format!("<{name}"))?;
    let (_, rest) = rest.split_once('>')?;
    let (inner, _) = rest.split_once(&format!("</{name}"))?;
    if !inner.contains("<rdf:li") {
        return Some(vec![inner]);
    }
    let items = inner.split("<rdf:li").skip(1).take(4);
    Some(items.filter_map(|i| i.split_once('>')?.1.split('<').next()).collect())
}

/// Adobe's metadata (`hdrgm` 1.0): none without it, or where the picture itself is the HDR one.
fn xmp_metadata(packet: &str) -> Option<Metadata> {
    // (its namespace's prefix: hdrgm, unless the packet says another)
    let (before, _) = packet.split_once("http://ns.adobe.com/hdr-gain-map/1.0/")?;
    let prefix = before.rsplit_once("xmlns:")?.1.split(['=', ' ']).next()?;
    let text = |name: &str| property(packet, &format!("{prefix}:{name}"));
    text("Version")?;
    if text("BaseRenditionIsHDR").is_some_and(|v| v.first().is_some_and(|v| v.trim().eq_ignore_ascii_case("true"))) {
        return None;
    }
    let numbers = |name: &str, default: Option<f32>| -> Option<[f32; 3]> {
        let Some(values) = text(name) else { return default.map(|d| [d; 3]) };
        let number = |v: &&str| v.trim().parse::<f32>().ok().filter(|v| v.is_finite());
        let values = values.iter().map(number).collect::<Option<Vec<f32>>>()?;
        match values[..] {
            [one] => Some([one; 3]),
            [r, g, b] => Some([r, g, b]),
            _ => None,
        }
    };
    Some(Metadata {
        min: numbers("GainMapMin", Some(0.0))?,
        max: numbers("GainMapMax", None)?,
        gamma: numbers("Gamma", Some(1.0))?,
        base_offset: numbers("OffsetSDR", Some(1.0 / 64.0))?,
        alternate_offset: numbers("OffsetHDR", Some(1.0 / 64.0))?,
        base_headroom: numbers("HDRCapacityMin", Some(0.0))?[0],
        alternate_headroom: numbers("HDRCapacityMax", None)?[0],
        base_primaries: true,
    })
}

/// ISO 21496-1's metadata, in an APP2 segment of the gain map: none without it, of a later version, or where the picture
/// itself is the HDR one.
fn iso_metadata(b: &[u8]) -> Option<Metadata> {
    let data = jpeg_segments(b).find_map(|(m, s)| if m == 0xE2 { s.strip_prefix(ISO) } else { None })?;
    let (head, body) = data.split_at_checked(5)?;
    if head[..2] != [0, 0] {
        return None; // (the least version that reads it: 0 is the only one)
    }
    let flags = head[4];
    if flags & 4 != 0 {
        return None; // (libultrahdr's: from an HDR picture down)
    }
    let mut words = body.as_chunks::<4>().0.iter().map(|w| u32::from_be_bytes(*w));
    // (libultrahdr's own flag, 8: one denominator for all of it, said first)
    let common = if flags & 8 != 0 { Some(words.next()?) } else { None };
    let mut fraction = |signed: bool| -> Option<f32> {
        let n = words.next()?;
        let d = match common {
            Some(d) => d,
            None => words.next()?,
        };
        let n = if signed { n as i32 as f64 } else { n as f64 };
        (d != 0).then_some((n / d as f64) as f32)
    };
    let (base_headroom, alternate_headroom) = (fraction(false)?, fraction(false)?);
    if alternate_headroom <= base_headroom {
        return None;
    }
    let channels = if flags & 0x80 != 0 { 3 } else { 1 };
    let mut values = [[0.0f32; 3]; 5];
    for c in 0..channels {
        for (i, value) in values.iter_mut().enumerate() {
            value[c] = fraction(i != 2)?; // (min, max, gamma — unsigned —, the offsets)
        }
    }
    if channels == 1 {
        values = values.map(|v| [v[0]; 3]);
    }
    let [min, max, gamma, base_offset, alternate_offset] = values;
    let base_primaries = flags & 0x40 != 0;
    Some(Metadata { min, max, gamma, base_offset, alternate_offset, base_headroom, alternate_headroom, base_primaries })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn near(a: [f32; 3], b: [f32; 3]) -> bool {
        a.iter().zip(b).all(|(a, b)| (a - b).abs() < 1e-5)
    }

    #[test]
    fn adobes_metadata_is_read_as_attributes_and_lists() {
        let attributes = r#"<x:xmpmeta><rdf:Description xmlns:hdrgm="http://ns.adobe.com/hdr-gain-map/1.0/"
            hdrgm:Version="1.0" hdrgm:GainMapMin="0" hdrgm:GainMapMax="1.56937" hdrgm:Gamma="1" hdrgm:OffsetSDR="0"
            hdrgm:OffsetHDR="0" hdrgm:HDRCapacityMin="0" hdrgm:HDRCapacityMax="1.56937"
            hdrgm:BaseRenditionIsHDR="False"/></x:xmpmeta>"#;
        let m = xmp_metadata(attributes).expect("read");
        assert!(near(m.max, [1.56937; 3]) && near(m.base_offset, [0.0; 3]) && m.alternate_headroom == 1.56937);
        let lists = r#"<rdf:Description xmlns:g='http://ns.adobe.com/hdr-gain-map/1.0/' g:Version='1.0'
            g:HDRCapacityMax = '3'><g:GainMapMax><rdf:Seq><rdf:li>1</rdf:li><rdf:li>2</rdf:li><rdf:li>3</rdf:li>
            </rdf:Seq></g:GainMapMax><g:Gamma>2.5</g:Gamma></rdf:Description>"#;
        let m = xmp_metadata(lists).expect("read");
        assert!(near(m.max, [1.0, 2.0, 3.0]) && near(m.gamma, [2.5; 3]) && near(m.min, [0.0; 3]));
        assert!(near(m.base_offset, [1.0 / 64.0; 3]), "the specification's default");
        for broken in [
            attributes.replace("False", "True"),
            attributes.replace("hdrgm:Version", "hdrgm:Other"),
            attributes.replace("hdrgm:GainMapMax=\"1.56937\"", ""),
            attributes.replace("hdrgm:GainMapMax=\"1.56937\"", "hdrgm:GainMapMax=\"NaN\""),
            attributes.replace("hdr-gain-map/1.0/", "other"),
        ] {
            assert_eq!(xmp_metadata(&broken), None, "{broken}");
        }
        for n in 0..attributes.len() {
            let _ = (xmp_metadata(&attributes[..n]), xmp_metadata(&lists[..n.min(lists.len())]));
        }
    }

    fn iso(flags: u8, words: &[i32]) -> Vec<u8> {
        let mut s = ISO.to_vec();
        s.extend([0, 0, 0, 0, flags]);
        words.iter().for_each(|w| s.extend(w.to_be_bytes()));
        let mut b = vec![0xFF, 0xD8, 0xFF, 0xE2];
        b.extend((s.len() as u16 + 2).to_be_bytes());
        b.extend(s);
        b
    }

    #[test]
    fn isos_metadata_is_read() {
        let one = [0, 1, 3, 1, -1, 2, 5, 2, 1, 2, 1, 64, -1, 64];
        let m = iso_metadata(&iso(0x40, &one)).expect("read");
        assert!(near(m.min, [-0.5; 3]) && near(m.max, [2.5; 3]) && near(m.gamma, [0.5; 3]));
        assert!(near(m.base_offset, [1.0 / 64.0; 3]) && near(m.alternate_offset, [-1.0 / 64.0; 3]));
        assert!((m.base_headroom, m.alternate_headroom, m.base_primaries) == (0.0, 3.0, true));
        let mut three = vec![10, 0, 30];
        (0..3).for_each(|c| three.extend([0, 10 * c, 10, 0, 0]));
        let m = iso_metadata(&iso(0x88, &three)).expect("read");
        assert!(near(m.max, [0.0, 1.0, 2.0]) && m.alternate_headroom == 3.0 && !m.base_primaries);
        // The picture the HDR one; a denominator of 0; cut short.
        assert_eq!(iso_metadata(&iso(0x40, &[3, 1, 0, 1, 0, 1, 1, 1, 1, 1, 0, 1, 0, 1])), None);
        assert_eq!(iso_metadata(&iso(0x40, &[0, 1, 3, 0, 0, 1, 1, 1, 1, 1, 0, 1, 0, 1])), None);
        for n in 0..one.len() {
            assert_eq!(iso_metadata(&iso(0x40, &one[..n])), None);
        }
    }

    #[test]
    fn written_metadata_is_read_back_the_same() {
        let one = Metadata {
            min: [-0.3; 3],
            max: [1.56937; 3],
            gamma: [1.0; 3],
            base_offset: [1.0 / 64.0; 3],
            alternate_offset: [1e-7; 3],
            base_headroom: 0.0,
            alternate_headroom: 1.56937,
            base_primaries: true,
        };
        let three = Metadata {
            min: [-16.0, 0.0, 0.25],
            max: [16.0, 2.0, 3.0],
            gamma: [0.01, 1.0, 100.0],
            base_offset: [0.0, 0.5, 1.0],
            base_primaries: false,
            ..one
        };
        for m in [one, three] {
            let xmp = m.xmp();
            let text = std::str::from_utf8(xmp.strip_prefix(XMP).unwrap()).unwrap();
            // (Adobe's has no other primaries to say)
            assert_eq!(xmp_metadata(text), Some(Metadata { base_primaries: true, ..m }));
            let iso = m.iso();
            let file = [&[0xFF, 0xD8, 0xFF, 0xE2][..], &(iso.len() as u16 + 2).to_be_bytes(), &iso].concat();
            let back = iso_metadata(&file).expect("read");
            let close = |a: [f32; 3], b: [f32; 3]| a.iter().zip(b).all(|(a, b)| (a - b).abs() <= 2e-9);
            assert!(back.channels().into_iter().zip(m.channels()).all(|(a, b)| close(a, b)), "{back:?}");
            assert_eq!((back.base_headroom, back.alternate_headroom), (m.base_headroom, m.alternate_headroom));
            assert_eq!(back.base_primaries, m.base_primaries);
            // (28 bytes of name, 5 of versions and flags, 2 headrooms, 5 numbers a channel, 8 bytes each)
            assert_eq!(iso.len(), 28 + 5 + 16 + 40 * if m == one { 1 } else { 3 });
        }
        assert_eq!([0.0, 1.0, -0.5, 1.0 / 64.0, 100.0].map(fraction), [[0, 1], [1, 1], [-1, 2], [1, 64], [100, 1]]);
    }

    #[test]
    fn as_much_is_applied_as_the_display_shows() {
        let map = Gainmap {
            display_ratio_for_full_hdr: 4.0,
            ..Gainmap::new(ImageBitmap::from_pixels(1, 1, vec![255; 4]).unwrap())
        };
        assert_eq!([0.5, 1.0, 2.0, 4.0, 8.0].map(|h| map.weight(h)), [0.0, 0.0, 0.5, 1.0, 1.0]);
        for broken in [
            Gainmap { gamma: [0.0; 3], ..map.clone() },
            Gainmap { ratio_max: [f32::INFINITY; 3], ..map.clone() },
            Gainmap { epsilon_sdr: [f32::NAN; 3], ..map.clone() },
            Gainmap { display_ratio_for_full_hdr: 1.0, ..map.clone() },
        ] {
            assert_eq!(broken.weight(8.0), 0.0);
        }
    }
}
