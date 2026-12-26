//! (stage 20) An image file's size read from its header alone (BitmapFactory's `inJustDecodeBounds`): every format's,
//! the size its full decode has (EXIF orientation applied as `decode_image_oriented` applies it), only the head of a
//! big file read, and broken headers none, never a panic.

use kompoz_graphics::*;
use std::io::{Cursor, Read, Seek, SeekFrom};
use std::sync::atomic::{AtomicUsize, Ordering};

// ---- Files written here -------------------------------------------------------------------------------------------

fn data(name: &str) -> Vec<u8> {
    std::fs::read(format!("{}/tests/data/{name}", env!("CARGO_MANIFEST_DIR"))).expect("a test file")
}

fn crc32(bytes: &[u8]) -> u32 {
    let mut c = !0u32;
    for &b in bytes {
        c ^= b as u32;
        for _ in 0..8 {
            c = if c & 1 != 0 { 0xEDB8_8320 ^ (c >> 1) } else { c >> 1 };
        }
    }
    !c
}

/// A TIFF structure (EXIF's) of one IFD with one orientation entry.
fn tiff(orientation: u16, little: bool) -> Vec<u8> {
    let (p16, p32): (fn(u16) -> [u8; 2], fn(u32) -> [u8; 4]) =
        if little { (u16::to_le_bytes, u32::to_le_bytes) } else { (u16::to_be_bytes, u32::to_be_bytes) };
    let mut t = if little { b"II".to_vec() } else { b"MM".to_vec() };
    t.extend(p16(42));
    t.extend(p32(8));
    t.extend(p16(1));
    t.extend(p16(0x0112));
    t.extend(p16(3));
    t.extend(p32(1));
    t.extend(p16(orientation));
    t.extend(p16(0));
    t.extend(p32(0));
    t
}

fn pixels(w: i32, h: i32) -> Vec<u8> {
    (0..w * h).flat_map(|i| [(i * 7) as u8, (i * 13) as u8, (i * 29) as u8, 255]).collect()
}

/// A JPEG of `w` x `h`, its EXIF orientation `orientation` if any.
fn jpeg(w: i32, h: i32, orientation: Option<u16>) -> Vec<u8> {
    let options = JpegOptions::new(90).with_exif(orientation.map(|o| tiff(o, false)));
    encode_jpeg_with(w, h, &pixels(w, h), &options).unwrap()
}

/// A PNG chunk.
fn png_chunk(kind: &[u8; 4], body: &[u8]) -> Vec<u8> {
    let mut typed = kind.to_vec();
    typed.extend(body);
    let mut c = (body.len() as u32).to_be_bytes().to_vec();
    c.extend(&typed);
    c.extend(crc32(&typed).to_be_bytes());
    c
}

/// A PNG of `w` x `h`, `before` (chunks) after its IHDR, then its `eXIf` chunk of `orientation` if any.
fn png(w: i32, h: i32, orientation: Option<u16>, before: &[u8]) -> Vec<u8> {
    let plain = encode_png(w, h, &pixels(w, h)).unwrap();
    let mut out = plain[..33].to_vec(); // (the signature and IHDR)
    out.extend(before);
    if let Some(o) = orientation {
        out.extend(png_chunk(b"eXIf", &tiff(o, false)));
    }
    out.extend(&plain[33..]);
    out
}

fn riff_chunk(kind: &[u8; 4], content: &[u8]) -> Vec<u8> {
    let mut c = kind.to_vec();
    c.extend((content.len() as u32).to_le_bytes());
    c.extend(content);
    c.resize(c.len().next_multiple_of(2), 0);
    c
}

fn riff(chunks: &[u8]) -> Vec<u8> {
    let mut file = b"RIFF".to_vec();
    file.extend(((chunks.len() + 4) as u32).to_le_bytes());
    file.extend(b"WEBP");
    file.extend(chunks);
    file
}

/// A lossless WebP's `VP8L` chunk of `w` x `h`.
fn vp8l(w: u32, h: u32) -> Vec<u8> {
    let mut file = Vec::new();
    let rgba = pixels(w as i32, h as i32);
    image_webp::WebPEncoder::new(&mut file).encode(&rgba, w, h, image_webp::ColorType::Rgba8).unwrap();
    file[12..].to_vec()
}

/// An extended WebP of `w` x `h` (its `VP8X` saying whether it has EXIF), `between` (chunks) after its picture, then
/// its `EXIF` chunk of `orientation` if any.
fn webp(w: u32, h: u32, orientation: Option<u16>, between: &[u8]) -> Vec<u8> {
    let le24 = |v: u32| v.to_le_bytes()[..3].to_vec();
    let flags = if orientation.is_some() { 0x08 } else { 0 };
    let mut chunks = riff_chunk(b"VP8X", &[vec![flags, 0, 0, 0], le24(w - 1), le24(h - 1)].concat());
    chunks.extend(vp8l(w, h));
    chunks.extend(between);
    if let Some(o) = orientation {
        chunks.extend(riff_chunk(b"EXIF", &tiff(o, true)));
    }
    riff(&chunks)
}

/// Color indices as LZW sub-blocks (a clear code before each, so no table is kept: plain, and what decoders read).
fn lzw(min_size: u8, indices: &[u8]) -> Vec<u8> {
    let size = min_size as u32 + 1;
    let (clear, end) = (1u32 << min_size, (1u32 << min_size) + 1);
    let (mut bits, mut count, mut bytes) = (0u64, 0u32, Vec::new());
    let mut put = |code: u32| {
        bits |= (code as u64) << count;
        count += size;
        while count >= 8 {
            bytes.push(bits as u8);
            bits >>= 8;
            count -= 8;
        }
    };
    for &i in indices {
        put(clear);
        put(i as u32);
    }
    put(end);
    put(0);
    let mut out = vec![min_size];
    for block in bytes.chunks(255) {
        out.push(block.len() as u8);
        out.extend(block);
    }
    out.push(0);
    out
}

/// A GIF whose logical screen is `screen`, its one frame at `rect` (x, y, w, h), a comment before it.
fn gif(screen: (u16, u16), rect: [u16; 4]) -> Vec<u8> {
    let mut b = b"GIF89a".to_vec();
    b.extend(screen.0.to_le_bytes());
    b.extend(screen.1.to_le_bytes());
    b.extend([0x80, 0, 0, 255, 0, 0, 0, 0, 255]); // (2 colors)
    b.extend(b"\x21\xFE\x05hello\x00");
    b.push(0x2C);
    rect.iter().for_each(|v| b.extend(v.to_le_bytes()));
    b.push(0);
    b.extend(lzw(2, &vec![1; rect[2] as usize * rect[3] as usize]));
    b.push(0x3B);
    b
}

/// A 24-bit BMP of `w` x `h` (a 40-byte header; top-down where `top_down`), or OS/2's 12-byte header.
fn bmp(w: i32, h: i32, top_down: bool, os2: bool) -> Vec<u8> {
    let stride = (w.unsigned_abs() as usize * 3).next_multiple_of(4);
    let rows = vec![0x55u8; stride * h.unsigned_abs() as usize];
    let header = if os2 { 12 } else { 40 };
    let offset = 14 + header;
    let mut out = b"BM".to_vec();
    out.extend(((offset + rows.len()) as u32).to_le_bytes());
    out.extend(0u32.to_le_bytes());
    out.extend((offset as u32).to_le_bytes());
    out.extend((header as u32).to_le_bytes());
    if os2 {
        out.extend((w as u16).to_le_bytes());
        out.extend((h as u16).to_le_bytes());
        out.extend(1u16.to_le_bytes());
        out.extend(24u16.to_le_bytes());
    } else {
        out.extend(w.to_le_bytes());
        out.extend((if top_down { -h } else { h }).to_le_bytes());
        out.extend(1u16.to_le_bytes());
        out.extend(24u16.to_le_bytes());
        for v in [0u32, rows.len() as u32, 2835, 2835, 0, 0] {
            out.extend(v.to_le_bytes());
        }
    }
    out.extend(rows);
    out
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

/// A HEIF (or AVIF, `brand`) whose item 1 is a `w` x `h` picture (its `ispe`; `irot`, `imir` if given), item 2 its
/// EXIF of `exif` if given, an `mdat` of `mdat_first` bytes before its `meta` (the picture's data, as some writers put
/// it), the EXIF's after it.
fn heif(
    brand: &[u8; 4],
    w: u32,
    h: u32,
    irot: Option<u8>,
    imir: Option<u8>,
    exif: Option<u16>,
    mdat_first: usize,
) -> Vec<u8> {
    let ftyp = boxed(b"ftyp", &[&brand[..], b"\0\0\0\0mif1", brand].concat());
    let pitm = full(b"pitm", 0, &1u16.to_be_bytes());
    let infe = |id: u16, kind: &[u8; 4]| full(b"infe", 2, &[&id.to_be_bytes()[..], &[0, 0], kind].concat());
    let mut infes = infe(1, b"hvc1");
    if exif.is_some() {
        infes.extend(infe(2, b"Exif"));
    }
    let count = if exif.is_some() { 2u16 } else { 1 };
    let iinf = full(b"iinf", 0, &[&count.to_be_bytes()[..], &infes].concat());
    let mut props = full(b"ispe", 0, &[w.to_be_bytes(), h.to_be_bytes()].concat());
    if let Some(r) = irot {
        props.extend(boxed(b"irot", &[r]));
    }
    if let Some(m) = imir {
        props.extend(boxed(b"imir", &[m]));
    }
    let associations = 1 + irot.is_some() as u8 + imir.is_some() as u8;
    let mut ipma = 1u32.to_be_bytes().to_vec();
    ipma.extend(1u16.to_be_bytes());
    ipma.push(associations);
    ipma.extend((1..=associations).map(|i| 0x80 | i));
    let iprp = boxed(b"iprp", &[boxed(b"ipco", &props), full(b"ipma", 0, &ipma)].concat());
    let exif_data = exif.map(|o| [&6u32.to_be_bytes()[..], b"Exif\0\0", &tiff(o, false)].concat());
    let iloc = |offset: u32, len: u32| {
        let mut c = vec![0x44, 0x00];
        c.extend(1u16.to_be_bytes());
        c.extend(2u16.to_be_bytes());
        c.extend([0, 0, 0, 1]);
        c.extend(offset.to_be_bytes());
        c.extend(len.to_be_bytes());
        full(b"iloc", 0, &c)
    };
    let meta = |iloc: &[u8]| {
        full(b"meta", 0, &[boxed(b"hdlr", &[0; 24]), pitm.clone(), iinf.clone(), iloc.to_vec(), iprp.clone()].concat())
    };
    let first = if mdat_first > 0 { boxed(b"mdat", &vec![0xAB; mdat_first]) } else { Vec::new() };
    let len = exif_data.as_ref().map_or(0, |d| d.len() as u32);
    let offset = (ftyp.len() + first.len() + meta(&iloc(0, len)).len() + 8) as u32;
    [ftyp, first, meta(&iloc(offset, len)), boxed(b"mdat", exif_data.as_deref().unwrap_or(&[]))].concat()
}

fn size(w: i32, h: i32) -> Option<IntSize> {
    Some(IntSize { width: w, height: h })
}

/// The size a file's full decode has (none where it isn't decoded here).
fn decoded(bytes: &[u8], policy: ExifOrientationPolicy) -> Option<IntSize> {
    decode_image_oriented(bytes, ImageRequestSize::original(), policy)
        .map(|b| IntSize { width: b.width(), height: b.height() })
}

const POLICIES: [ExifOrientationPolicy; 3] =
    [ExifOrientationPolicy::Ignore, ExifOrientationPolicy::RespectPerformant, ExifOrientationPolicy::RespectAll];

// ---- The sizes ----------------------------------------------------------------------------------------------------

#[test]
fn each_format_has_the_size_its_header_says() {
    let cases: Vec<(&str, Vec<u8>, Option<IntSize>, &str)> = vec![
        ("jpeg", jpeg(24, 10, None), size(24, 10), "image/jpeg"),
        ("png", png(7, 3, None, &[]), size(7, 3), "image/png"),
        ("webp lossless", riff(&vp8l(9, 5)), size(9, 5), "image/webp"),
        ("webp extended", webp(11, 4, None, &[]), size(11, 4), "image/webp"),
        ("gif", gif((6, 4), [0, 0, 6, 4]), size(6, 4), "image/gif"),
        ("gif grown by its frame", gif((4, 4), [2, 1, 5, 3]), size(7, 4), "image/gif"),
        ("bmp", bmp(5, 3, false, false), size(5, 3), "image/bmp"),
        ("bmp top-down", bmp(5, 3, true, false), size(5, 3), "image/bmp"),
        ("bmp os/2", bmp(4, 2, false, true), size(4, 2), "image/bmp"),
        ("heic", data("heif/plain.heic"), size(800, 600), "image/heif"),
        ("heic thumbnailed", data("heif/thumb.heic"), size(800, 600), "image/heif"),
        ("avif", data("heif/thumb.avif"), size(800, 600), "image/avif"),
        ("heif written", heif(b"heic", 4032, 3024, None, None, None, 0), size(4032, 3024), "image/heif"),
        ("jpeg progressive", data("progressive.jpg"), None, "image/jpeg"),
    ];
    for (what, bytes, expected, mime_type) in cases {
        let bounds = decode_image_bounds(Cursor::new(&bytes), ExifOrientationPolicy::Ignore).expect(what);
        assert_eq!(bounds.mime_type, mime_type, "{what}");
        assert_eq!(bounds.orientation, ExifOrientation::NORMAL, "{what}");
        let found = image_size_of_bytes(&bytes);
        if let Some(expected) = expected {
            assert_eq!(found, Some(expected), "{what}");
        }
        assert_eq!(image_size_of_reader(Cursor::new(&bytes)), found, "{what}: a reader as bytes");
        // (what KompozR decodes itself is decoded at that size)
        if !mime_type.ends_with("heif") && !mime_type.ends_with("avif") {
            assert_eq!(decoded(&bytes, ExifOrientationPolicy::RespectAll), found, "{what}: decoded");
        }
    }
}

/// Every test picture KompozR decodes has the size its decode has, by every policy.
#[test]
fn every_test_picture_has_its_decoded_size() {
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/data");
    let mut files = Vec::new();
    for sub in ["", "jpeg", "webp"] {
        for entry in std::fs::read_dir(dir.join(sub)).unwrap().flatten() {
            let path = entry.path();
            if matches!(path.extension().and_then(|e| e.to_str()), Some("jpg" | "webp")) {
                files.push(path);
            }
        }
    }
    assert!(files.len() > 30, "{}", files.len());
    for path in files {
        let bytes = std::fs::read(&path).unwrap();
        for policy in POLICIES {
            let Some(expected) = decoded(&bytes, policy) else { continue };
            let bounds = decode_image_bounds(Cursor::new(&bytes), policy);
            assert_eq!(bounds.map(|b| b.size()), Some(expected), "{} {policy:?}", path.display());
        }
        assert_eq!(image_size(&path), image_size_of_bytes(&bytes), "{}: a path as bytes", path.display());
    }
}

#[test]
fn orientations_5_to_8_swap_the_sides_in_every_format_that_holds_one() {
    for o in 1..=8u16 {
        let swapped = (5..=8).contains(&o);
        let shown = |w: i32, h: i32| if swapped { size(h, w) } else { size(w, h) };
        let files = [
            ("jpeg", jpeg(20, 8, Some(o)), (20, 8), true),
            ("png", png(6, 2, Some(o), &[]), (6, 2), false),
            ("webp", webp(10, 4, Some(o), &[]), (10, 4), true),
            ("heif exif", heif(b"heic", 40, 30, None, None, Some(o), 0), (40, 30), true),
        ];
        for (what, bytes, (w, h), performant) in files {
            assert_eq!(image_size_of_bytes(&bytes), shown(w, h), "{what} {o}");
            let bounds = decode_image_bounds(Cursor::new(&bytes), ExifOrientationPolicy::RespectAll).unwrap();
            assert_eq!((bounds.width, bounds.height, bounds.orientation), (w, h, ExifOrientation(o)), "{what} {o}");
            let ignored = decode_image_bounds(Cursor::new(&bytes), ExifOrientationPolicy::Ignore).unwrap();
            assert_eq!(ignored.size(), size(w, h).unwrap(), "{what} {o}: ignored");
            let performant_size = decode_image_bounds(Cursor::new(&bytes), ExifOrientationPolicy::RespectPerformant);
            let expected = if performant { shown(w, h) } else { size(w, h) };
            assert_eq!(performant_size.map(|b| b.size()), expected, "{what} {o}: RESPECT_PERFORMANT");
            // The same orientation decode_image_oriented reads (the same code), and a decode of that size.
            for policy in POLICIES {
                let read = decode_image_bounds(Cursor::new(&bytes), policy).unwrap().orientation;
                assert_eq!(exif_orientation(&bytes, policy), read, "{what} {o} {policy:?}");
                if what != "heif exif" {
                    assert_eq!(
                        decoded(&bytes, policy),
                        decode_image_bounds(Cursor::new(&bytes), policy).map(|b| b.size())
                    );
                }
            }
        }
    }
    // A HEIF's `irot` and `imir` (before its EXIF's tag, as its decoders apply them).
    let turned = heif(b"heic", 40, 30, Some(1), None, Some(1), 0);
    assert_eq!(image_size_of_bytes(&turned), size(30, 40));
    assert_eq!(image_size_of_bytes(&heif(b"avif", 40, 30, Some(2), Some(1), Some(6), 0)), size(40, 30));
    assert_eq!(image_size_of_bytes(&heif(b"heic", 40, 30, Some(3), Some(0), None, 0)), size(30, 40));
    // A WebP's EXIF chunk whose VP8X doesn't say it has one (as some writers leave it) is still read.
    let mut flagless = webp(10, 4, Some(6), &[]);
    flagless[20] = 0;
    assert_eq!(image_size_of_bytes(&flagless), size(4, 10));
    // The camera's photo of the tests.
    assert_eq!(image_size_of_bytes(&data("rotated.jpg")), size(8, 16));
}

// ---- Only the head --------------------------------------------------------------------------------------------------

/// A reader that counts the bytes read from it and its seeks.
struct Counting<R> {
    inner: R,
    read: usize,
    seeks: usize,
}

impl<R: Read> Read for Counting<R> {
    fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
        let n = self.inner.read(buf)?;
        self.read += n;
        Ok(n)
    }
}

impl<R: Seek> Seek for Counting<R> {
    fn seek(&mut self, to: SeekFrom) -> std::io::Result<u64> {
        self.seeks += 1;
        self.inner.seek(to)
    }
}

/// `bytes`' size and how much of it was read for it.
fn counted(bytes: &[u8]) -> (Option<IntSize>, usize) {
    let mut reader = Counting { inner: Cursor::new(bytes), read: 0, seeks: 0 };
    let found = image_size_of_reader(&mut reader);
    (found, reader.read)
}

#[test]
fn only_the_head_of_a_big_file_is_read() {
    const BIG: usize = 24 << 20;
    // A JPEG with big APPn segments (an ICC profile's, XMP's) before its frame, and its scan's data after.
    let mut big_jpeg = jpeg(32, 16, Some(6));
    let at = 2 + 2 + u16::from_be_bytes([big_jpeg[4], big_jpeg[5]]) as usize; // (past SOI and the EXIF)
    let mut segments = Vec::new();
    for marker in [0xE2u8, 0xE2, 0xE1, 0xED] {
        segments.extend([0xFF, marker, 0xFF, 0xFF]);
        segments.extend(vec![0x11; 0xFFFD]);
    }
    big_jpeg.splice(at..at, segments);
    let end = big_jpeg.len() - 2;
    big_jpeg.splice(end..end, vec![0x22; BIG]); // (more of the scan)
    // A WebP whose EXIF comes after a big picture (an animation's frames' worth).
    let big_webp = webp(64, 32, Some(8), &riff_chunk(b"ANIM", &vec![0; BIG]));
    // A PNG with a big chunk before its eXIf, and big data after.
    let big_png = png(8, 4, Some(5), &png_chunk(b"zTXt", &vec![0; BIG]));
    // A HEIF whose picture's data comes before its `meta`, its EXIF after.
    let big_heif = heif(b"heic", 4000, 3000, None, None, Some(6), BIG);
    for (what, bytes, expected) in [
        ("jpeg", big_jpeg, size(16, 32)),
        ("webp", big_webp, size(32, 64)),
        ("png", big_png, size(4, 8)),
        ("heif", big_heif, size(3000, 4000)),
    ] {
        let (found, read) = counted(&bytes);
        assert_eq!(found, expected, "{what}");
        assert!(read <= 32 << 10, "{what}: {read} bytes of {} read", bytes.len());
    }
}

// ---- Broken files ---------------------------------------------------------------------------------------------------

#[test]
fn a_file_cut_short_has_its_size_or_none_never_a_panic() {
    let files = [
        jpeg(20, 8, Some(6)),
        png(6, 2, Some(7), &[]),
        webp(10, 4, Some(5), &[]),
        riff(&vp8l(9, 5)),
        gif((6, 4), [0, 0, 6, 4]),
        bmp(5, 3, true, false),
        bmp(4, 2, false, true),
        heif(b"heic", 40, 30, Some(1), Some(0), Some(6), 64),
        data("heif/thumb.heic"),
        data("heif/thumb.avif"),
        data("progressive.jpg"),
    ];
    for bytes in files {
        let whole = image_size_of_bytes(&bytes).expect("the whole file's size");
        let stored = decode_image_bounds(Cursor::new(&bytes), ExifOrientationPolicy::Ignore).unwrap().size();
        for n in 0..bytes.len() {
            let found = image_size_of_bytes(&bytes[..n]);
            // (its header cut, none; its orientation cut, the size as stored)
            assert!(found.is_none() || found == Some(whole) || found == Some(stored), "{n}: {found:?}");
            if n < 10 {
                assert_eq!(found, None, "{n}");
            }
        }
    }
}

#[test]
fn broken_headers_have_none() {
    let jpeg_of = |segments: &[u8]| [&[0xFF, 0xD8][..], segments].concat();
    let cases: Vec<(&str, Vec<u8>)> = vec![
        ("nothing", vec![]),
        ("not an image", b"just some text, long enough".to_vec()),
        ("jpeg: no frame", jpeg_of(&[0xFF, 0xE0, 0, 4, 0, 0, 0xFF, 0xDA, 0, 2, 0xFF, 0xD9])),
        ("jpeg: a frame too short", jpeg_of(&[0xFF, 0xC0, 0, 4, 8, 0, 0xFF, 0xD9])),
        ("jpeg: a segment shorter than its length", jpeg_of(&[0xFF, 0xE0, 0, 1, 0xFF, 0xC0, 0, 11, 8, 0, 1, 0, 1])),
        ("jpeg: a frame of no height", jpeg_of(&[0xFF, 0xC0, 0, 11, 8, 0, 0, 0, 9, 1, 1, 0x11, 0])),
        ("jpeg: fill bytes without end", jpeg_of(&[0xFF; 4096])),
        ("jpeg: garbage without end", jpeg_of(&[0x00; 4096])),
        ("png: no IHDR", [&b"\x89PNG\r\n\x1a\n"[..], &png_chunk(b"IDAT", &[0; 13])].concat()),
        ("png: no width", [&b"\x89PNG\r\n\x1a\n"[..], &png_chunk(b"IHDR", &[0; 13])].concat()),
        ("png: too wide", {
            let ihdr = [&u32::MAX.to_be_bytes()[..], &1u32.to_be_bytes(), &[8, 6, 0, 0, 0]].concat();
            [&b"\x89PNG\r\n\x1a\n"[..], &png_chunk(b"IHDR", &ihdr)].concat()
        }),
        ("webp: a chunk past the end", riff(&[&b"VP8L"[..], &u32::MAX.to_le_bytes()].concat())),
        ("webp: a lossy picture's start code wrong", riff(&riff_chunk(b"VP8 ", &[0; 10]))),
        ("webp: a lossless picture's signature wrong", riff(&riff_chunk(b"VP8L", &[0; 5]))),
        ("webp: no picture", riff(&riff_chunk(b"ICCP", &[0; 10]))),
        ("gif: no screen", b"GIF89a\0\0\0\0\0\0\0".to_vec()),
        ("bmp: no width", bmp(0, 3, false, false)),
        ("bmp: a negative width", bmp(-5, 3, false, false)),
        ("bmp: no height", bmp(5, 0, false, false)),
        ("bmp: a header of no known size", {
            let mut b = bmp(5, 3, false, false);
            b[14] = 20;
            b
        }),
        ("bmp: the most negative height", {
            let mut b = bmp(5, 3, false, false);
            b[22..26].copy_from_slice(&i32::MIN.to_le_bytes());
            b
        }),
        ("heif: no meta", boxed(b"ftyp", b"heic\0\0\0\0mif1heic")),
        (
            "heif: a box of a 64-bit size too big",
            [boxed(b"ftyp", b"heic\0\0\0\0heic"), {
                let mut b = 1u32.to_be_bytes().to_vec();
                b.extend(b"mdat");
                b.extend(u64::MAX.to_be_bytes());
                b
            }]
            .concat(),
        ),
        (
            "heif: a box smaller than its header",
            [boxed(b"ftyp", b"heic\0\0\0\0heic"), vec![0, 0, 0, 3, b'm', b'e', b't', b'a']].concat(),
        ),
        (
            "heif: an mdat to the end, no meta",
            [boxed(b"ftyp", b"heic\0\0\0\0heic"), vec![0, 0, 0, 0, b'm', b'd', b'a', b't', 1, 2, 3]].concat(),
        ),
        ("heif: no ispe", {
            let mut b = heif(b"heic", 40, 30, None, None, None, 0);
            let at = b.windows(4).position(|w| w == b"ispe").unwrap();
            b[at..at + 4].copy_from_slice(b"yyyy");
            b
        }),
        (
            "heif: an empty pitm last",
            [boxed(b"ftyp", b"heic\0\0\0\0heic"), full(b"meta", 0, &boxed(b"pitm", &[]))].concat(),
        ),
    ];
    for (what, bytes) in cases {
        assert_eq!(image_size_of_bytes(&bytes), None, "{what}");
        for policy in POLICIES {
            assert_eq!(decode_image_bounds(Cursor::new(&bytes), policy), None, "{what} {policy:?}");
            let _ = exif_orientation(&bytes, policy);
        }
    }
}

// ---- The platform's part --------------------------------------------------------------------------------------------

static FALLBACK_CALLS: AtomicUsize = AtomicUsize::new(0);

/// A HEIF whose boxes can't be read here is asked of the platform's decoder (its size as stored, the file's
/// orientation applied here); nothing else is; a URI is opened by the platform's opener.
#[test]
fn the_platform_answers_for_what_cant_be_read_here() {
    let mut broken = heif(b"heic", 40, 30, Some(3), None, None, 0);
    let at = broken.windows(4).position(|w| w == b"ispe").unwrap();
    broken[at..at + 4].copy_from_slice(b"xxxx");
    set_image_bounds_fallback(Some(|bytes| {
        FALLBACK_CALLS.fetch_add(1, Ordering::SeqCst);
        let whole = bytes.get(4..8) == Some(b"ftyp");
        (whole && bytes.windows(4).any(|w| w == b"xxxx")).then_some((4000, 3000))
    }));
    assert_eq!(image_size_of_bytes(&broken), size(3000, 4000), "turned by its irot");
    // (a file with no `meta`, its walk ended by the file's end, read whole from where it starts in its reader)
    let no_meta = [boxed(b"ftyp", b"heic\0\0\0\0mif1heic"), boxed(b"mdat", b"xxxx")].concat();
    let mut embedded = Cursor::new([vec![7; 100], no_meta].concat());
    embedded.set_position(100);
    assert_eq!(image_size_of_reader(&mut embedded), size(4000, 3000));
    let calls = FALLBACK_CALLS.load(Ordering::SeqCst);
    assert_eq!(image_size_of_bytes(b"not an image at all, nothing to ask"), None);
    assert_eq!(image_size_of_bytes(&data("heif/plain.heic")), size(800, 600));
    assert_eq!(FALLBACK_CALLS.load(Ordering::SeqCst), calls, "only for a HEIF that can't be read");
    set_image_bounds_fallback(None);
    assert_eq!(image_size_of_bytes(&broken), None);

    let dir = std::env::temp_dir().join(format!("kompoz-image-size-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let file = dir.join("photo.jpg");
    std::fs::write(&file, jpeg(20, 8, Some(6))).unwrap();
    assert_eq!(image_size(&file), size(8, 20));
    assert_eq!(image_size(dir.join("missing.jpg")), None);
    assert_eq!(image_size("content://media/1"), None, "no opener: no URIs");
    // (a provider's file, and one's bytes: a pipe's, read whole)
    set_image_file_opener(Some(|uri| {
        let dir = std::env::temp_dir().join(format!("kompoz-image-size-{}", std::process::id()));
        match uri {
            "content://media/1" => Some(Box::new(std::fs::File::open(dir.join("photo.jpg")).ok()?)),
            "content://media/3" => Some(Box::new(Cursor::new(png(6, 2, Some(8), &[])))),
            _ => None,
        }
    }));
    assert_eq!(image_size("content://media/1"), size(8, 20));
    assert_eq!(image_size("content://media/2"), None);
    assert_eq!(image_size("content://media/3"), size(2, 6));
    assert_eq!(image_size(&file), size(8, 20), "a path still a path");
    set_image_file_opener(None);
    let _ = std::fs::remove_dir_all(&dir);
}
