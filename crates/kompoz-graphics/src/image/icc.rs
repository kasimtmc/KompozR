//! ICC profiles read from image files (a JPEG's APP2 segments, a WebP's `ICCP` chunk, a PNG's `iCCP`) and what they
//! say: the profiles of cameras, displays and editors, a matrix and a curve a channel (Display P3, Adobe RGB, ProPhoto
//! RGB, sRGB), or a gray one's curve. One of tables alone (a printer's, a scanner's), of CMYK, or a broken one says
//! nothing: the picture is taken as sRGB.

use super::colors::{Curve, FileColors, ImageColors};
use crate::video::grading::{Matrix3, invert, mul};
use std::borrow::Cow;

/// CIE XYZ at D50 (ICC's) to linear sRGB, adapted by Bradford's matrix.
const D50_TO_SRGB: Matrix3 = [
    [3.133_856, -1.616_866_7, -0.490_614_6],
    [-0.978_768_4, 1.916_141_5, 0.033_454],
    [0.071_945_3, -0.228_991_4, 1.405_242_7],
];

/// How bright an HDR picture that doesn't say it is taken to be, in cd/m².
pub(super) const HDR_PEAK: f32 = 1000.0;

fn be16(b: &[u8], at: usize) -> Option<u16> {
    Some(u16::from_be_bytes(b.get(at..at.checked_add(2)?)?.try_into().ok()?))
}

fn be32(b: &[u8], at: usize) -> Option<u32> {
    Some(u32::from_be_bytes(b.get(at..at.checked_add(4)?)?.try_into().ok()?))
}

/// An s15Fixed16Number.
fn fixed(b: &[u8], at: usize) -> Option<f32> {
    Some(be32(b, at)? as i32 as f32 / 65536.0)
}

/// A tag's data.
fn tag<'a>(profile: &'a [u8], signature: &[u8; 4]) -> Option<&'a [u8]> {
    let count = be32(profile, 128)?.min(256) as usize;
    for i in 0..count {
        let entry = profile.get(132 + i * 12..144 + i * 12)?;
        if &entry[..4] == signature {
            let (at, size) = (be32(entry, 4)? as usize, be32(entry, 8)? as usize);
            return profile.get(at..at.checked_add(size)?);
        }
    }
    None
}

/// An `XYZ ` tag's first value.
fn xyz(profile: &[u8], signature: &[u8; 4]) -> Option<[f32; 3]> {
    let t = tag(profile, signature)?;
    if !t.starts_with(b"XYZ ") {
        return None;
    }
    Some([fixed(t, 8)?, fixed(t, 12)?, fixed(t, 16)?])
}

/// A curve tag (`curv` or `para`).
fn curve(profile: &[u8], signature: &[u8; 4]) -> Option<Curve> {
    let t = tag(profile, signature)?;
    let curve = match t.get(..4)? {
        b"curv" => match be32(t, 8)? as usize {
            0 => Curve::gamma(1.0),
            1 => Curve::gamma(be16(t, 12)? as f32 / 256.0),
            n => {
                let values = t.get(12..12usize.checked_add(n.checked_mul(2)?)?)?;
                Curve::Table(values.as_chunks::<2>().0.iter().map(|v| u16::from_be_bytes(*v)).collect())
            }
        },
        b"para" => {
            let p = |i: usize| fixed(t, 12 + i * 4);
            let g = p(0)?;
            let (a, b, c, d, e, f) = match be16(t, 8)? {
                0 => (1.0, 0.0, 0.0, 0.0, 0.0, 0.0),
                1 | 2 => {
                    // (a x + b)^g from -b/a up, below it 0 — both with c added in type 2.
                    let (a, b) = (p(1)?, p(2)?);
                    let up = if be16(t, 8)? == 2 { p(3)? } else { 0.0 };
                    (a, b, 0.0, if a == 0.0 { 0.0 } else { -b / a }, up, up)
                }
                3 => (p(1)?, p(2)?, p(3)?, p(4)?, 0.0, 0.0),
                4 => (p(1)?, p(2)?, p(3)?, p(4)?, p(5)?, p(6)?),
                _ => return None,
            };
            Curve::Parametric { g, a, b, c, d, e, f }
        }
        _ => return None,
    };
    curve.valid().then_some(curve)
}

/// What a profile says of a picture of `channels` (1: gray, 3: color); none where it says nothing that can be used.
pub(super) fn profile_colors(profile: &[u8], channels: u8) -> Option<FileColors> {
    if profile.get(36..40)? != b"acsp" {
        return None;
    }
    // ICC 4.4's code points: what an HDR profile's matrix and curves can't say.
    if let Some(t) = tag(profile, b"cicp")
        && t.starts_with(b"cicp")
        && let Some(&[primaries, transfer, 0, range]) = t.get(8..12)
        && let Some(colors) = FileColors::of_h273(primaries, transfer, range != 0, HDR_PEAK)
    {
        return Some(if channels == 1 { colors.of_gray() } else { colors });
    }
    match (profile.get(16..20)?, channels) {
        (b"GRAY", 1) => {
            let k = curve(profile, b"kTRC")?;
            Some(FileColors::Sdr { curves: [k.clone(), k.clone(), k], colors: None, limited: false })
        }
        (b"RGB ", 1 | 3) if profile.get(20..24)? == b"XYZ " => {
            let (r, g, b) = (xyz(profile, b"rXYZ")?, xyz(profile, b"gXYZ")?, xyz(profile, b"bXYZ")?);
            let to_xyz: Matrix3 = std::array::from_fn(|i| [r[i], g[i], b[i]]);
            let colors = ImageColors::of_matrix(mul(&D50_TO_SRGB, &to_xyz))?;
            let curves = [curve(profile, b"rTRC")?, curve(profile, b"gTRC")?, curve(profile, b"bTRC")?];
            let colors = FileColors::Sdr { curves, colors, limited: false };
            Some(if channels == 1 { colors.of_gray() } else { colors })
        }
        _ => None,
    }
}

/// A JPEG's segments up to its picture's data: each one's marker and content. Ends at anything that isn't one.
pub(super) fn jpeg_segments(b: &[u8]) -> impl Iterator<Item = (u8, &[u8])> {
    let mut at = 2;
    std::iter::from_fn(move || {
        loop {
            if *b.get(at)? != 0xFF {
                return None;
            }
            match *b.get(at + 1)? {
                0xFF => at += 1, // (fill byte)
                0x01 | 0xD0..=0xD8 => at += 2,
                0xD9 | 0xDA => return None,
                marker => {
                    let length = be16(b, at + 2)? as usize;
                    let segment = b.get(at + 4..at + 2 + length)?;
                    at += 2 + length;
                    return Some((marker, segment));
                }
            }
        }
    })
}

/// A file's ICC profile (a JPEG's, a PNG's, a WebP's) as it is, whatever it says; none without one. What
/// [`JpegOptions::with_icc_profile`](super::JpegOptions::with_icc_profile) puts into the JPEG written from its pixels.
pub fn read_icc_profile(bytes: &[u8]) -> Option<Vec<u8>> {
    if super::codec::is_jpeg(bytes) {
        Some(jpeg_profile(bytes)?.0.into_owned())
    } else if bytes.starts_with(super::codec::PNG_SIGNATURE) {
        png_profile(bytes)
    } else if bytes.starts_with(b"RIFF") && bytes.get(8..12) == Some(b"WEBP") {
        webp_profile(bytes).map(<[u8]>::to_vec)
    } else {
        None
    }
}

/// What a JPEG's profile says; none without one.
pub(super) fn jpeg_colors(b: &[u8]) -> Option<FileColors> {
    let (profile, channels) = jpeg_profile(b)?;
    profile_colors(&profile, channels)
}

/// The most of a profile an APP2 segment holds, past its header and its two numbers.
const PROFILE_PART: usize = 65535 - 2 - 14;

/// A profile as APP2 segments' contents (ICC.1 Annex B.4: numbered from 1, each with their count); none where it is
/// empty, or more than 255 of them hold.
pub(super) fn profile_segments(profile: &[u8]) -> Option<Vec<Vec<u8>>> {
    let count = u8::try_from(profile.len().div_ceil(PROFILE_PART)).ok().filter(|n| *n > 0)?;
    let parts = profile.chunks(PROFILE_PART).zip(1..=count);
    Some(parts.map(|(part, number)| [b"ICC_PROFILE\0", &[number, count][..], part].concat()).collect())
}

/// A profile (ICC 4.3) of `colors`' primaries (none: sRGB's) with sRGB's curve.
pub(super) fn profile_of(colors: Option<ImageColors>) -> Vec<u8> {
    fn values(kind: &[u8; 4], head: &[u8], values: &[f32]) -> Vec<u8> {
        let fixed = values.iter().flat_map(|v| ((*v as f64 * 65536.0).round() as i32).to_be_bytes());
        kind.iter().chain(&[0; 4]).chain(head).copied().chain(fixed).collect()
    }
    // (one record, en-US, its text 28 bytes in)
    fn text(text: &str) -> Vec<u8> {
        let utf16: Vec<u8> = text.encode_utf16().flat_map(u16::to_be_bytes).collect();
        let mut t = b"mluc\0\0\0\0\0\0\0\x01\0\0\0\x0cenUS".to_vec();
        t.extend((utf16.len() as u32).to_be_bytes());
        t.extend(28u32.to_be_bytes());
        t.extend(utf16);
        t
    }
    let d50 = invert(&D50_TO_SRGB);
    let to_xyz = colors.map_or(d50, |c| mul(&d50, &c.to_srgb));
    let colorant = |c: usize| values(b"XYZ ", &[], &to_xyz.map(|row| row[c]));
    let curve = values(b"para", &[0, 3, 0, 0], &[2.4, 1.0 / 1.055, 0.055 / 1.055, 1.0 / 12.92, 0.04045]);
    // (how white at D65 was adapted to D50: Bradford's)
    let adapted = [1.04788, 0.02292, -0.05022, 0.02959, 0.99048, -0.01707, -0.00925, 0.01508, 0.75168];
    let tags: [(&[u8; 4], Vec<u8>); 10] = [
        (b"desc", text("Gain map")),
        (b"cprt", text("No copyright")),
        (b"wtpt", values(b"XYZ ", &[], &[0.9642, 1.0, 0.8249])),
        (b"chad", values(b"sf32", &[], &adapted)),
        (b"rXYZ", colorant(0)),
        (b"gXYZ", colorant(1)),
        (b"bXYZ", colorant(2)),
        (b"rTRC", curve.clone()),
        (b"gTRC", curve.clone()),
        (b"bTRC", curve),
    ];
    let mut p = vec![0u8; 128];
    p[8..10].copy_from_slice(&[4, 0x30]);
    p[12..24].copy_from_slice(b"mntrRGB XYZ ");
    p[24..30].copy_from_slice(&[7, 0xEA, 0, 1, 0, 1]); // (made on 2026-01-01: the same bytes every time)
    p[36..40].copy_from_slice(b"acsp");
    p[68..80].copy_from_slice(&values(b"XYZ ", &[], &[0.9642, 1.0, 0.8249])[8..]);
    p.extend((tags.len() as u32).to_be_bytes());
    let mut at = 132 + tags.len() * 12;
    for (signature, data) in &tags {
        p.extend(*signature);
        p.extend((at as u32).to_be_bytes());
        p.extend((data.len() as u32).to_be_bytes());
        at += data.len().next_multiple_of(4);
    }
    for (_, data) in &tags {
        p.extend(data);
        p.resize(p.len().next_multiple_of(4), 0);
    }
    let size = (p.len() as u32).to_be_bytes();
    p[..4].copy_from_slice(&size);
    p
}

/// A JPEG's profile (in APP2 segments, numbered from 1, of one count) and how many channels its picture has; none
/// without one.
fn jpeg_profile(b: &[u8]) -> Option<(Cow<'_, [u8]>, u8)> {
    let mut parts: Vec<(u8, &[u8])> = Vec::new();
    let mut count = 0;
    let mut channels = 0;
    for (marker, segment) in jpeg_segments(b) {
        match marker {
            0xE2 => {
                if let Some([number, of, data @ ..]) = segment.strip_prefix(b"ICC_PROFILE\0")
                    // (a number said twice: the first)
                    && !parts.iter().any(|(n, _)| n == number)
                {
                    count = *of;
                    parts.push((*number, data));
                }
            }
            0xC0..=0xC3 | 0xC5..=0xC7 | 0xC9..=0xCB | 0xCD..=0xCF => channels = *segment.get(5)?,
            _ => {}
        }
    }
    parts.sort_by_key(|(number, _)| *number);
    if parts.is_empty() || parts.len() != count as usize || parts.iter().zip(1..).any(|((n, _), i)| *n as usize != i) {
        return None;
    }
    let profile: Cow<[u8]> = match parts[..] {
        [(_, whole)] => whole.into(),
        _ => parts.iter().flat_map(|(_, part)| part.iter().copied()).collect::<Vec<u8>>().into(),
    };
    Some((profile, channels))
}

/// What a WebP's profile says (its `ICCP` chunk); none without one.
pub(super) fn webp_colors(b: &[u8]) -> Option<FileColors> {
    profile_colors(webp_profile(b)?, 3)
}

fn webp_profile(b: &[u8]) -> Option<&[u8]> {
    let mut at = 12usize;
    loop {
        let kind = b.get(at..at + 4)?;
        let size = u32::from_le_bytes(b.get(at + 4..at + 8)?.try_into().ok()?) as usize;
        if kind == b"ICCP" {
            return b.get(at + 8..(at + 8).checked_add(size)?);
        }
        at = (at + 8).checked_add(size)?.checked_add(size & 1)?;
    }
}

/// What a PNG's profile says (its first `iCCP` chunk before the picture's data); none without one.
pub(super) fn png_colors(b: &[u8], channels: u8) -> Option<FileColors> {
    profile_colors(&png_profile(b)?, channels)
}

fn png_profile(b: &[u8]) -> Option<Vec<u8>> {
    let mut at = 8usize;
    let chunk = loop {
        let size = be32(b, at)? as usize;
        let end = at.checked_add(size)?.checked_add(12)?;
        match b.get(at + 4..at + 8)? {
            b"iCCP" => break b.get(at..end)?,
            b"IDAT" | b"IEND" => return None,
            _ => at = end,
        }
    };
    inflated(chunk)
}

/// The profile an `iCCP` chunk holds, deflated, of 4 MB at most (a few KB of it can say gigabytes): read by the png
/// crate, whose own limit is for the whole file, from a PNG of one pixel with this chunk in it.
fn inflated(chunk: &[u8]) -> Option<Vec<u8>> {
    const MOST: usize = 4 << 20;
    if chunk.len() > MOST {
        return None;
    }
    let mut file = super::codec::PNG_SIGNATURE.to_vec();
    file.extend_from_slice(b"\0\0\0\x0dIHDR\0\0\0\x01\0\0\0\x01\x08\0\0\0\0\x3a\x7e\x9b\x55");
    file.extend_from_slice(chunk);
    file.extend_from_slice(
        b"\0\0\0\x0aIDAT\x78\x9c\x63\x60\0\0\0\x02\0\x01\x48\xaf\xa4\x71\0\0\0\0IEND\xae\x42\x60\x82",
    );
    let decoder = png::Decoder::new_with_limits(std::io::Cursor::new(file), png::Limits { bytes: 2 * MOST });
    let reader = decoder.read_info().ok()?;
    reader.info().icc_profile.as_ref().map(|p| p.to_vec())
}

#[cfg(test)]
pub(super) mod tests {
    use super::super::colors::Conversion;
    use super::*;
    use crate::colorspace::ColorSpaces;

    /// A profile of these tags, its header saying `space` in XYZ.
    pub(crate) fn profile(space: &[u8; 4], tags: &[(&[u8; 4], Vec<u8>)]) -> Vec<u8> {
        let mut p = vec![0u8; 128];
        p[8] = 4;
        p[12..16].copy_from_slice(b"mntr");
        p[16..20].copy_from_slice(space);
        p[20..24].copy_from_slice(b"XYZ ");
        p[36..40].copy_from_slice(b"acsp");
        p.extend((tags.len() as u32).to_be_bytes());
        let mut at = 132 + tags.len() * 12;
        for (signature, data) in tags {
            p.extend(*signature);
            p.extend((at as u32).to_be_bytes());
            p.extend((data.len() as u32).to_be_bytes());
            at += data.len();
        }
        tags.iter().for_each(|(_, data)| p.extend(data));
        let size = (p.len() as u32).to_be_bytes();
        p[..4].copy_from_slice(&size);
        p
    }

    fn numbers(kind: &[u8; 4], head: &[u8], values: &[f64]) -> Vec<u8> {
        let mut t = kind.to_vec();
        t.extend([0; 4]);
        t.extend(head);
        values.iter().for_each(|v| t.extend(((v * 65536.0).round() as i32).to_be_bytes()));
        t
    }

    fn para(kind: u8, values: &[f64]) -> Vec<u8> {
        numbers(b"para", &[0, kind, 0, 0], values)
    }

    fn curv(values: &[u16]) -> Vec<u8> {
        let mut t = b"curv\0\0\0\0".to_vec();
        t.extend((values.len() as u32).to_be_bytes());
        values.iter().for_each(|v| t.extend(v.to_be_bytes()));
        t
    }

    const SRGB_CURVE: [f64; 5] = [2.4, 1.0 / 1.055, 0.055 / 1.055, 1.0 / 12.92, 0.04045];
    /// The colorants published profiles hold (D50).
    const SRGB: [[f64; 3]; 3] = [[0.43607, 0.22249, 0.01392], [0.38515, 0.71687, 0.09708], [0.14307, 0.06061, 0.7141]];
    const DISPLAY_P3: [[f64; 3]; 3] =
        [[0.51512, 0.2412, -0.00105], [0.29198, 0.69225, 0.04189], [0.1571, 0.06657, 0.78407]];
    const ADOBE: [[f64; 3]; 3] =
        [[0.60974, 0.31111, 0.01947], [0.20528, 0.62567, 0.06087], [0.14919, 0.06322, 0.74457]];

    fn rgb(colorants: [[f64; 3]; 3], curve: Vec<u8>) -> Vec<u8> {
        let [r, g, b] = colorants.map(|c| numbers(b"XYZ ", &[], &c));
        let tags = [(b"rXYZ", r), (b"gXYZ", g), (b"bXYZ", b)];
        let curves = [b"rTRC", b"gTRC", b"bTRC"].map(|t| (t, curve.clone()));
        profile(b"RGB ", &tags.into_iter().chain(curves).collect::<Vec<_>>())
    }

    fn read(profile: &[u8], channels: u8) -> Option<(Conversion, Option<ImageColors>)> {
        profile_colors(profile, channels).map(|c| c.conversion(256))
    }

    #[test]
    fn the_profiles_of_cameras_and_editors_are_read() {
        // Display P3: its curve sRGB's, so the bytes stay; its primaries carried.
        let (conversion, colors) = read(&rgb(DISPLAY_P3, para(3, &SRGB_CURVE)), 3).unwrap();
        assert!(matches!(conversion, Conversion::None));
        let (got, want) = (colors.unwrap(), ImageColors::display_p3());
        assert!(got.to_srgb.iter().flatten().zip(want.to_srgb.iter().flatten()).all(|(a, b)| (a - b).abs() < 2e-3));
        assert!(std::ptr::eq(got.color_space().unwrap(), &crate::colorspace::ColorSpaces::DisplayP3));
        // Adobe RGB (1998): gamma 563/256.
        let (conversion, colors) = read(&rgb(ADOBE, curv(&[563])), 3).unwrap();
        // 64/255 to the power 2.19922 is 0.04783 of light: sRGB's 61.8; 200's 0.58608, 201.3.
        assert_eq!(conversion.pixel([64, 200, 255]), Some([62, 201, 255]));
        assert!((colors.unwrap().to_srgb[0][0] - 1.3983).abs() < 3e-3);
        // sRGB, by its formula or by a table of 1024 (the v2 profile everyone has): nothing at all.
        let table: Vec<u16> = (0..1024)
            .map(|i| {
                let v = i as f64 / 1023.0;
                let l = if v <= 0.04045 { v / 12.92 } else { ((v + 0.055) / 1.055).powf(2.4) };
                (l * 65535.0).round() as u16
            })
            .collect();
        for curve in [para(3, &SRGB_CURVE), curv(&table)] {
            let (conversion, colors) = read(&rgb(SRGB, curve), 3).unwrap();
            assert!(matches!(conversion, Conversion::None) && colors.is_none());
        }
        // A gray one's curve; a color profile on a gray picture: its curve alone.
        let gray = profile(b"GRAY", &[(b"kTRC", curv(&[256]))]);
        let (conversion, colors) = read(&gray, 1).unwrap();
        // Linear light of 55/255: sRGB's 127.95.
        assert!(conversion.pixel([55; 3]) == Some([128; 3]) && colors.is_none());
        let (conversion, colors) = read(&rgb(ADOBE, curv(&[563])), 1).unwrap();
        assert!(conversion.pixel([64; 3]) == Some([62; 3]) && colors.is_none());
    }

    #[test]
    fn every_parametric_curve_is_its_formula() {
        let (g, a, b) = (2.0, 0.8, 0.2);
        let at = |kind: u8, values: &[f64], x: f32| {
            let p = profile(b"GRAY", &[(b"kTRC", para(kind, values))]);
            curve(&p, b"kTRC").expect("a curve").light(x)
        };
        let near = |got: f32, want: f32| assert!((got - want).abs() < 1e-3, "{got} {want}");
        near(at(0, &[g], 0.5), 0.25);
        near(at(1, &[g, a, b], 0.5), 0.36);
        near(at(1, &[g, 1.25, -0.25], 0.1), 0.0);
        near(at(2, &[g, 0.7, 0.2, 0.1], 0.5), 0.4025);
        near(at(3, &[g, a, b, 0.5, 0.25], 0.2), 0.1);
        near(at(3, &[g, a, b, 0.5, 0.25], 0.5), 0.36);
        near(at(4, &[g, a, b, 0.5, 0.25, 0.01, 0.02], 0.2), 0.12);
        near(at(4, &[g, a, b, 0.5, 0.25, 0.01, 0.02], 0.5), 0.37);
        let table = profile(b"GRAY", &[(b"kTRC", curv(&[0, 13107, 65535]))]);
        near(curve(&table, b"kTRC").unwrap().light(0.25), 0.1);
        near(curve(&table, b"kTRC").unwrap().light(0.75), 0.6);
    }

    #[test]
    fn profiles_that_say_nothing_to_go_by_are_none() {
        let good = rgb(DISPLAY_P3, para(3, &SRGB_CURVE));
        assert!(read(&good, 4).is_none(), "a CMYK picture");
        assert!(read(&profile(b"CMYK", &[(b"A2B0", vec![0; 64])]), 4).is_none());
        assert!(read(&profile(b"GRAY", &[(b"kTRC", curv(&[563]))]), 3).is_none(), "a gray profile on a color one");
        assert!(read(&profile(b"RGB ", &[(b"A2B0", vec![0; 64])]), 3).is_none(), "tables alone");
        assert!(read(&rgb([[0.0; 3]; 3], curv(&[563])), 3).is_none());
        assert!(read(&rgb([DISPLAY_P3[0]; 3], curv(&[563])), 3).is_none());
        for curve in [
            curv(&[0]),
            curv(&[5, 5]),
            para(0, &[-3.0]),
            para(3, &[30000.0, -30000.0, 30000.0, 0.0, 0.0]),
            para(1, &[2.0, 0.0, 0.0]),
            para(9, &[2.0]),
            para(4, &[2.0, 1.0]),
            vec![],
        ] {
            assert!(read(&rgb(DISPLAY_P3, curve.clone()), 3).is_none(), "{curve:?}");
        }
        // Cut short anywhere, or any byte of it another: never a panic.
        for n in 0..good.len() {
            let _ = read(&good[..n], 3);
            for v in [0, 0x7F, 0x80, 0xFF] {
                let mut other = good.clone();
                other[n] = v;
                let _ = read(&other, 3);
            }
        }
    }

    #[test]
    fn a_made_profile_says_its_primaries() {
        for colors in [None, Some(ImageColors::display_p3()), ImageColors::of_primaries(&ColorSpaces::Bt2020)] {
            let made = profile_of(colors);
            assert_eq!(be32(&made, 0), Some(made.len() as u32));
            let (conversion, back) = read(&made, 3).unwrap();
            assert!(matches!(conversion, Conversion::None) && ImageColors::same(back, colors));
            assert_eq!(back.is_some(), colors.is_some());
            // (every tag on a multiple of 4)
            assert!((0..10).all(|i| be32(&made, 136 + i * 12).unwrap().is_multiple_of(4)));
            assert_eq!(tag(&made, b"desc").unwrap()[28..], *b"\0G\0a\0i\0n\0 \0m\0a\0p");
        }
    }

    #[test]
    fn code_points_in_a_profile_come_first() {
        let cicp = |p: u8, t: u8| profile(b"RGB ", &[(b"cicp", [b"cicp\0\0\0\0", &[p, t, 0, 1][..]].concat())]);
        let (conversion, colors) = read(&cicp(12, 13), 3).unwrap();
        assert!(matches!(conversion, Conversion::None) && colors == Some(ImageColors::display_p3()));
        assert!(matches!(read(&cicp(9, 16), 3).unwrap(), (Conversion::ToneMap(_), None)));
        assert!(read(&cicp(2, 2), 3).is_none());
    }

    fn app2(number: u8, of: u8, data: &[u8]) -> Vec<u8> {
        let mut s = vec![0xFF, 0xE2];
        s.extend(((data.len() + 16) as u16).to_be_bytes());
        s.extend(b"ICC_PROFILE\0");
        s.extend([number, of]);
        s.extend(data);
        s
    }

    #[test]
    fn a_jpegs_profile_comes_together_from_its_segments() {
        let profile = rgb(DISPLAY_P3, para(3, &SRGB_CURVE));
        let whole = profile_colors(&profile, 3);
        assert!(whole.is_some());
        let frame = [0xFF, 0xC0, 0, 17, 8, 0, 8, 0, 8, 3, 1, 0x11, 0, 2, 0x11, 0, 3, 0x11, 0];
        let file = |segments: &[Vec<u8>]| [&[0xFF, 0xD8][..], &segments.concat(), &frame, &[0xFF, 0xDA, 0, 2]].concat();
        let (a, b, c) = (&profile[..100], &profile[100..300], &profile[300..]);
        assert_eq!(jpeg_colors(&file(&[app2(1, 1, &profile)])), whole);
        assert_eq!(jpeg_colors(&file(&[app2(1, 3, a), app2(2, 3, b), app2(3, 3, c)])), whole);
        assert_eq!(jpeg_colors(&file(&[app2(3, 3, c), app2(1, 3, a), app2(2, 3, b)])), whole);
        for missing in [vec![app2(1, 3, a), app2(3, 3, c)], vec![app2(0, 1, &profile)], vec![app2(1, 0, a)], vec![]] {
            assert!(jpeg_colors(&file(&missing)).is_none());
        }
    }
}
