//! Images decoded smaller as they are decoded (PNG, WebP; stage 19 WP-K; JPEG without DCT scaling, stage 20; GIF and
//! BMP: tests/animation.rs, tests/image.rs): what comes out is what decoding the whole image and scaling it down gives
//! (`scale_down`: the same averages, to the bit, for every kind of PNG, WebP and JPEG), at
//! every size the request makes (odd sides too), turned as the file says; and an exact size (Coil's
//! `Precision.EXACT`) is met exactly, its pixels near the whole image's area average.

use kompoz_graphics::*;

// ---- Helpers ------------------------------------------------------------------------------------------------------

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

/// `raw` as a zlib stream of stored blocks.
fn zlib_stored(raw: &[u8]) -> Vec<u8> {
    let mut z = vec![0x78, 0x01];
    let blocks: Vec<&[u8]> = if raw.is_empty() { vec![&[]] } else { raw.chunks(65535).collect() };
    for (i, block) in blocks.iter().enumerate() {
        let len = block.len() as u16;
        z.push((i + 1 == blocks.len()) as u8);
        z.extend_from_slice(&len.to_le_bytes());
        z.extend_from_slice(&(!len).to_le_bytes());
        z.extend_from_slice(block);
    }
    let (mut a, mut b) = (1u32, 0u32);
    for &x in raw {
        a = (a + x as u32) % 65521;
        b = (b + a) % 65521;
    }
    z.extend_from_slice(&(b << 16 | a).to_be_bytes());
    z
}

/// The bits of one pixel's samples (`channels` of `depth` bits) of a test picture: a pattern of `x`, `y` and the
/// channel, transparent in places (alpha), with every value of a low depth.
fn sample(x: usize, y: usize, c: usize, depth: u8) -> u16 {
    let v = (x * 37 + y * 11 + c * 101 + (x * y) % 7 * 29) as u32;
    let max = (1u32 << depth) - 1;
    (v.wrapping_mul(2654435761) >> 7) as u16 & max as u16
}

/// A PNG `w` x `h` of PNG color type `color` (0 gray, 2 RGB, 3 palette, 4 gray + alpha, 6 RGBA) at `depth` bits,
/// interlaced (Adam7) or not, with the chunks given before its data (PLTE, tRNS, gAMA, cICP …).
fn png(w: usize, h: usize, depth: u8, color: u8, interlaced: bool, before: &[(&[u8; 4], Vec<u8>)]) -> Vec<u8> {
    png_of(w, h, depth, color, interlaced, before, sample)
}

/// A picture that changes smoothly: gradients, its alpha too.
fn smooth(x: usize, y: usize, c: usize, _depth: u8) -> u16 {
    match c {
        0 => (x * 255 / 400) as u16,
        1 => (y * 255 / 300) as u16,
        2 => ((x + y) / 3) as u16,
        _ => (128 + (x as i32 - 200).abs() / 2) as u16,
    }
}

/// The same of the pattern `f` gives.
#[allow(clippy::type_complexity)]
fn png_of(
    w: usize,
    h: usize,
    depth: u8,
    color: u8,
    interlaced: bool,
    before: &[(&[u8; 4], Vec<u8>)],
    f: fn(usize, usize, usize, u8) -> u16,
) -> Vec<u8> {
    let channels = match color {
        0 | 3 => 1,
        2 => 3,
        4 => 2,
        _ => 4,
    };
    // A row of pixels (`xs`) packed as the file has them, its filter byte (none) first.
    let row = |y: usize, xs: &mut dyn Iterator<Item = usize>| -> Vec<u8> {
        let mut bits: Vec<u16> = Vec::new();
        for x in xs {
            for c in 0..channels {
                bits.push(f(x, y, c, depth));
            }
        }
        let mut out = vec![0u8];
        match depth {
            16 => bits.iter().for_each(|v| out.extend_from_slice(&v.to_be_bytes())),
            8 => out.extend(bits.iter().map(|v| *v as u8)),
            d => {
                let per = 8 / d as usize;
                for chunk in bits.chunks(per) {
                    let mut byte = 0u8;
                    for (i, v) in chunk.iter().enumerate() {
                        byte |= (*v as u8) << (8 - d as usize * (i + 1));
                    }
                    out.push(byte);
                }
            }
        }
        out
    };
    let mut raw = Vec::new();
    if interlaced {
        for (x0, y0, dx, dy) in
            [(0, 0, 8, 8), (4, 0, 8, 8), (0, 4, 4, 8), (2, 0, 4, 4), (0, 2, 2, 4), (1, 0, 2, 2), (0, 1, 1, 2)]
        {
            if x0 >= w || y0 >= h {
                continue;
            }
            for y in (y0..h).step_by(dy) {
                raw.extend(row(y, &mut (x0..w).step_by(dx)));
            }
        }
    } else {
        for y in 0..h {
            raw.extend(row(y, &mut (0..w)));
        }
    }
    let mut out = b"\x89PNG\r\n\x1a\n".to_vec();
    let mut chunk = |kind: &[u8; 4], body: &[u8]| {
        out.extend_from_slice(&(body.len() as u32).to_be_bytes());
        let mut typed = kind.to_vec();
        typed.extend_from_slice(body);
        out.extend_from_slice(&typed);
        out.extend_from_slice(&crc32(&typed).to_be_bytes());
    };
    let mut ihdr = Vec::new();
    ihdr.extend_from_slice(&(w as u32).to_be_bytes());
    ihdr.extend_from_slice(&(h as u32).to_be_bytes());
    ihdr.extend_from_slice(&[depth, color, 0, 0, interlaced as u8]);
    chunk(b"IHDR", &ihdr);
    for (kind, body) in before {
        chunk(kind, body);
    }
    chunk(b"IDAT", &zlib_stored(&raw));
    chunk(b"IEND", &[]);
    out
}

/// A palette of `n` colors and alphas for them (a tRNS chunk).
fn palette(n: usize) -> Vec<(&'static [u8; 4], Vec<u8>)> {
    let plte = (0..n).flat_map(|i| [(i * 53) as u8, (i * 97 + 13) as u8, (255 - i * 31 % 256) as u8]).collect();
    let trns = (0..n).map(|i| if i % 3 == 0 { 0 } else { (i * 71) as u8 }).collect();
    vec![(b"PLTE", plte), (b"tRNS", trns)]
}

/// A bitmap's pixels as they are stored (in its own colors where it has some).
fn stored(image: &ImageBitmap) -> Vec<u8> {
    image.cpu_copy().1.as_ref().clone()
}

/// The request that has an image `w` x `h` decoded 1/`s` its size (a power of two).
fn for_sample(w: usize, s: usize) -> ImageRequestSize {
    ImageRequestSize::new((w / s).max(1) as i32, 0, false)
}

/// Decoded smaller for each power of two that makes it smaller, it is the whole image scaled down, to the bit.
fn same_as_scaled_down(bytes: &[u8], what: &str) {
    near_scaled_down(bytes, what, 0);
}

/// The same within `tolerance` (where colors are converted after the average, as a PNG's 8-bit HDR or curves of its
/// own are: fewer pixels to convert; the whole image's were converted before).
fn near_scaled_down(bytes: &[u8], what: &str, tolerance: i32) {
    let whole = decode_image(bytes, ImageRequestSize::original()).unwrap_or_else(|| panic!("{what} decodes"));
    let (w, h) = (whole.width() as usize, whole.height() as usize);
    let mut s = 2;
    while s <= w.max(2) * 2 {
        let size = for_sample(w, s);
        let sample = image_sample_size(w as i32, h as i32, size) as usize;
        let small = decode_image(bytes, size).unwrap_or_else(|| panic!("{what} decodes at 1/{sample}"));
        let reference = scale_down(&whole, sample as i32);
        assert_eq!((small.width(), small.height()), (reference.width(), reference.height()), "{what} 1/{sample}");
        assert_eq!((small.width() as usize, small.height() as usize), (w.div_ceil(sample), h.div_ceil(sample)));
        let off = stored(&small).iter().zip(stored(&reference)).map(|(a, b)| (*a as i32 - b as i32).abs()).max();
        assert!(off.unwrap_or(0) <= tolerance, "{what} at 1/{sample}: off by {off:?} from the whole image scaled down");
        assert_eq!(small.color_space(), whole.color_space(), "{what}");
        s *= 2;
    }
}

// ---- PNG ----------------------------------------------------------------------------------------------------------

#[test]
fn a_png_decoded_smaller_is_the_whole_one_scaled_down_for_every_kind() {
    let sizes = [(37, 23), (1, 1), (1, 50), (50, 1), (64, 64), (129, 66)];
    // (color type, depths)
    let kinds: [(u8, &[u8]); 5] =
        [(0, &[1, 2, 4, 8, 16]), (2, &[8, 16]), (3, &[1, 2, 4, 8]), (4, &[8, 16]), (6, &[8, 16])];
    for (w, h) in sizes {
        for (color, depths) in kinds {
            for &depth in depths {
                for interlaced in [false, true] {
                    let chunks = if color == 3 { palette(1 << depth) } else { Vec::new() };
                    let bytes = png(w, h, depth, color, interlaced, &chunks);
                    let what = format!("{w}x{h} color {color} depth {depth} interlaced {interlaced}");
                    same_as_scaled_down(&bytes, &what);
                }
            }
        }
    }
}

#[test]
fn a_pngs_gamma_transparent_color_and_wide_colors_come_out_as_in_the_whole_one() {
    let (w, h) = (45, 31);
    // A gamma of its own (libpng's tables before the average), 8 and 16 bits.
    for depth in [8, 16] {
        for interlaced in [false, true] {
            let gamma = vec![(b"gAMA", 100_000u32.to_be_bytes().to_vec())];
            same_as_scaled_down(&png(w, h, depth, 2, interlaced, &gamma), &format!("gAMA {depth} {interlaced}"));
            // A transparent color (tRNS of a gray or RGB picture).
            let gray = vec![(b"tRNS", sample(3, 4, 0, depth).to_be_bytes().to_vec())];
            same_as_scaled_down(&png(w, h, depth, 0, interlaced, &gray), &format!("gray tRNS {depth} {interlaced}"));
            let rgb: Vec<u8> = (0..3).flat_map(|c| sample(5, 6, c, depth).to_be_bytes()).collect();
            same_as_scaled_down(&png(w, h, depth, 2, interlaced, &[(b"tRNS", rgb)]), &format!("rgb tRNS {depth}"));
            // Display P3 (cICP): 16 bits converted before they are cut to 8, 8 bits kept in P3.
            let p3 = vec![(b"cICP", vec![12, 13, 0, 1])];
            same_as_scaled_down(&png(w, h, depth, 6, interlaced, &p3), &format!("cICP P3 {depth} {interlaced}"));
            // PQ (HDR), tone mapped as it is decoded.
            let pq = vec![(b"cICP", vec![9, 16, 0, 1])];
            // (8 bits: tone mapped after the average, of a smooth picture near what it is before.)
            let tolerance = if depth == 8 { 6 } else { 0 };
            let bytes = png_of(w, h, depth, 2, interlaced, &pq, smooth);
            near_scaled_down(&bytes, &format!("cICP PQ {depth} {interlaced}"), tolerance);
        }
    }
}

#[test]
fn a_cut_short_png_decoded_smaller_is_none_as_the_whole_one_is() {
    let bytes = png(40, 40, 8, 6, false, &[]);
    let idat = bytes.windows(4).position(|w| w == b"IDAT").expect("IDAT");
    let cut = &bytes[..idat + 400];
    assert!(decode_image(cut, ImageRequestSize::original()).is_none());
    assert!(decode_image(cut, for_sample(40, 4)).is_none());
}

#[test]
fn a_rotated_png_is_decoded_smaller_by_its_upright_size() {
    // An eXIf chunk saying 6 (turned a quarter): read with RespectAll.
    let exif = {
        let mut tiff = b"MM\0\x2a\0\0\0\x08\0\x01\x01\x12\0\x03\0\0\0\x01\0\x06\0\0\0\0\0\0".to_vec();
        tiff.truncate(26);
        tiff
    };
    let bytes = png(80, 20, 8, 2, true, &[(b"eXIf", exif)]);
    let policy = ExifOrientationPolicy::RespectAll;
    let whole = decode_image_oriented(&bytes, ImageRequestSize::original(), policy).expect("decodes");
    assert_eq!((whole.width(), whole.height()), (20, 80));
    // 5 x 20 wanted as shown: 1/4.
    let small = decode_image_oriented(&bytes, ImageRequestSize::new(5, 20, false), policy).expect("decodes");
    assert_eq!((small.width(), small.height()), (5, 20));
    assert!(stored(&small) == stored(&scale_down(&whole, 4)));
}

// ---- JPEG ---------------------------------------------------------------------------------------------------------

/// Every JPEG of the tests (baseline, progressive, in scans of a component each, with restart markers, every sampling,
/// gray, RGB, CMYK; one big enough for several threads), and one cut short.
fn jpegs() -> Vec<(String, Vec<u8>)> {
    let dir = format!("{}/tests/data/jpeg", env!("CARGO_MANIFEST_DIR"));
    let mut names: Vec<String> = std::fs::read_dir(&dir)
        .expect("the JPEGs")
        .filter_map(|entry| entry.ok()?.file_name().into_string().ok())
        .filter(|name| name.ends_with(".jpg"))
        .map(|name| format!("jpeg/{name}"))
        .collect();
    names.sort();
    names.extend(["cmyk.jpg", "gray.jpg", "halves.jpg", "progressive.jpg", "rotated.jpg"].map(String::from));
    let mut files: Vec<(String, Vec<u8>)> = names.into_iter().map(|name| (name.clone(), data(&name))).collect();
    let whole = data("jpeg/2x2.jpg");
    files.push(("cut short".into(), whole[..whole.len() - 250].to_vec()));
    files
}

#[test]
fn a_jpeg_decoded_smaller_without_dct_scaling_is_the_whole_one_scaled_down() {
    for (name, bytes) in jpegs() {
        same_as_scaled_down(&bytes, &name);
    }
}

// ---- An exact size ------------------------------------------------------------------------------------------------

#[test]
fn an_exact_size_is_coils() {
    // Fit: the factor of the side that limits it; fill: of the other; up as well as down; each side rounded.
    let fit = ImageRequestSize::new(300, 300, false).with_exact(true);
    assert_eq!(exact_image_size(4000, 3000, fit), Some((300, 225)));
    assert_eq!(exact_image_size(3000, 4000, fit), Some((225, 300)));
    let fill = ImageRequestSize::new(300, 300, true).with_exact(true);
    assert_eq!(exact_image_size(4000, 3000, fill), Some((400, 300)));
    assert_eq!(exact_image_size(100, 50, fit), Some((300, 150)));
    // One side given: that one met.
    assert_eq!(exact_image_size(1001, 333, ImageRequestSize::new(0, 100, false)), Some((301, 100)));
    // Within the maximum, and at least a pixel.
    let max = ImageRequestSize::new(10_000, 10_000, false).with_max_size(2000, 2000);
    assert_eq!(exact_image_size(4000, 1000, max), Some((2000, 500)));
    assert_eq!(exact_image_size(10_000, 1, ImageRequestSize::new(100, 100, false)), Some((100, 1)));
    // Nothing asked for: none.
    assert_eq!(exact_image_size(400, 300, ImageRequestSize::default()), None);
}

#[test]
fn an_exact_size_is_met_and_near_the_area_average() {
    let (w, h) = (403, 299);
    let bytes = png_of(w, h, 8, 6, false, &[], smooth);
    let whole = decode_image(&bytes, ImageRequestSize::original()).expect("decodes");
    for (tw, th, fill) in [(100, 100, false), (100, 100, true), (37, 0, false), (0, 41, false), (800, 800, false)] {
        let size = ImageRequestSize::new(tw, th, fill).with_exact(true);
        let want = exact_image_size(w as i32, h as i32, size).expect("a size");
        let image = decode_image(&bytes, size).expect("decodes");
        assert_eq!((image.width(), image.height()), want, "{tw}x{th} fill {fill}");
        // Not exact: a power of two at or above it.
        let inexact = decode_image(&bytes, size.with_exact(false)).expect("decodes");
        assert!(inexact.width() >= want.0.min(w as i32) && inexact.height() >= want.1.min(h as i32));
    }
    // Its pixels within a few steps of the whole one's averaged over what each covers, by its total alpha.
    let size = ImageRequestSize::new(100, 0, false).with_exact(true);
    let image = decode_image(&bytes, size).expect("decodes");
    let (ow, oh) = (image.width() as usize, image.height() as usize);
    let (a, b) = (stored(&whole), stored(&image));
    let mut worst = 0i32;
    for oy in 1..oh - 1 {
        for ox in 1..ow - 1 {
            let (x0, x1) = (ox as f64 * w as f64 / ow as f64, (ox + 1) as f64 * w as f64 / ow as f64);
            let (y0, y1) = (oy as f64 * h as f64 / oh as f64, (oy + 1) as f64 * h as f64 / oh as f64);
            let mut sum = [0f64; 4];
            let mut total = 0f64;
            for y in y0.floor() as usize..(y1.ceil() as usize).min(h) {
                for x in x0.floor() as usize..(x1.ceil() as usize).min(w) {
                    let cover =
                        (x1.min(x as f64 + 1.0) - x0.max(x as f64)) * (y1.min(y as f64 + 1.0) - y0.max(y as f64));
                    let p = &a[(y * w + x) * 4..(y * w + x) * 4 + 4];
                    let alpha = p[3] as f64 * cover;
                    for c in 0..3 {
                        sum[c] += p[c] as f64 * alpha;
                    }
                    sum[3] += alpha;
                    total += cover;
                }
            }
            let q = &b[(oy * ow + ox) * 4..(oy * ow + ox) * 4 + 4];
            worst = worst.max((q[3] as i32 - (sum[3] / total).round() as i32).abs());
            if sum[3] > 0.0 && q[3] > 8 {
                for c in 0..3 {
                    worst = worst.max((q[c] as i32 - (sum[c] / sum[3]).round() as i32).abs());
                }
            }
        }
    }
    // (Two boxes, the power of two's whole one and the rest's partial one, against one: within a few steps.)
    assert!(worst <= 3, "off by {worst}");
}

#[test]
fn a_jpeg_and_a_gif_come_out_at_an_exact_size_too() {
    for name in ["halves.jpg", "progressive.jpg"] {
        let bytes = data(name);
        let whole = decode_image(&bytes, ImageRequestSize::original()).expect("decodes");
        let size = ImageRequestSize::new(13, 13, false).with_exact(true);
        let want = exact_image_size(whole.width(), whole.height(), size).expect("a size");
        let image = decode_image(&bytes, size).expect("decodes");
        assert_eq!((image.width(), image.height()), want, "{name}");
        let dct = decode_image(&bytes, size.with_jpeg_dct_scaling(true)).expect("decodes");
        assert_eq!((dct.width(), dct.height()), want, "{name} DCT");
    }
}

// ---- WebP ---------------------------------------------------------------------------------------------------------

/// Pictures written by `tests/data/webp/make.py` (Pillow's libwebp): lossy of an odd size, lossy with a lossless
/// alpha chunk, lossless (a photo, with alpha, palettes of 2, 4 and 16 colors packed into a pixel, and of 200, and
/// one bigger than the decoder's window of 2^20 pixels: references across the window's wrap), animated.
const WEBPS: [&str; 10] = [
    "lossy_odd",
    "lossy_alpha",
    "lossless_photo",
    "lossless_alpha",
    "lossless_pal2",
    "lossless_pal4",
    "lossless_pal16",
    "lossless_pal200",
    "lossless_big",
    "animated_alpha",
];

/// image-webp's decoding of a still WebP (what KompozR's decoders were made from, decoding the whole frame at once).
fn image_webp(bytes: &[u8]) -> (u32, u32, Vec<u8>) {
    let mut decoder = image_webp::WebPDecoder::new(std::io::Cursor::new(bytes)).expect("a WebP");
    let (w, h) = decoder.dimensions();
    let mut buffer = vec![0u8; decoder.output_buffer_size().expect("a size")];
    decoder.read_image(&mut buffer).expect("decodes");
    let rgba = if decoder.has_alpha() {
        buffer
    } else {
        buffer.as_chunks::<3>().0.iter().flat_map(|p| [p[0], p[1], p[2], 255]).collect()
    };
    (w, h, rgba)
}

#[test]
fn a_webp_decoded_a_row_at_a_time_is_image_webps_to_the_bit() {
    for name in WEBPS.iter().filter(|n| !n.starts_with("animated")).copied().chain(["lossy_big"]) {
        let bytes = data(&format!("webp/{name}.webp"));
        let (w, h, want) = image_webp(&bytes);
        let image = decode_image(&bytes, ImageRequestSize::original()).unwrap_or_else(|| panic!("{name} decodes"));
        assert_eq!((image.width() as u32, image.height() as u32), (w, h), "{name}");
        assert!(stored(&image) == want, "{name}: not image-webp's pixels");
    }
}

#[test]
fn a_webp_decoded_smaller_is_the_whole_one_scaled_down() {
    for name in WEBPS {
        same_as_scaled_down(&data(&format!("webp/{name}.webp")), name);
    }
}

#[test]
fn an_animated_webps_frames_decoded_smaller_are_its_whole_frames_scaled_down() {
    let bytes = data("webp/animated_alpha.webp");
    let size = ImageRequestSize::original().with_allow_animation(true);
    let whole = decode_image(&bytes, size).expect("decodes");
    let small = decode_image(&bytes, ImageRequestSize::new(30, 0, false).with_allow_animation(true)).expect("decodes");
    let (mut a, mut b) = (whole.animation().expect("animated").frames(), small.animation().expect("animated").frames());
    let mut n = 0;
    while let (Some(fa), Some(fb)) = (a.next_frame(), b.next_frame()) {
        let reference = scale_down(&ImageBitmap::from_pixels(fa.width, fa.height, fa.rgba).expect("a bitmap"), 4);
        assert_eq!((fb.width, fb.height), (reference.width(), reference.height()));
        assert!(fb.rgba == *reference.pixels(), "frame {n}");
        n += 1;
    }
    assert_eq!(n, 4);
    // At an exact size each frame is too.
    let exact = ImageRequestSize::new(50, 50, false).with_exact(true).with_allow_animation(true);
    let image = decode_image(&bytes, exact).expect("decodes");
    let mut frames = image.animation().expect("animated").frames();
    while let Some(frame) = frames.next_frame() {
        assert_eq!((frame.width, frame.height), (image.width(), image.height()));
    }
    assert_eq!((image.width(), image.height()), (50, 38));
}

/// `alpha` filtered by the WebP container's filter `filter` (1 horizontal, 2 vertical, 3 gradient), as an encoder
/// does it.
fn filtered(alpha: &[u8], w: usize, filter: u8) -> Vec<u8> {
    let at = |x: usize, y: usize| alpha[y * w + x] as i16;
    let h = alpha.len() / w;
    let mut out = Vec::with_capacity(alpha.len());
    for y in 0..h {
        for x in 0..w {
            let predictor = match (filter, x, y) {
                (0, _, _) | (_, 0, 0) => 0,
                (1, 0, _) => at(0, y - 1),
                (1, _, _) => at(x - 1, y),
                (2, _, 0) => at(x - 1, 0),
                (2, _, _) => at(x, y - 1),
                (_, 0, _) => at(0, y - 1),
                (_, _, 0) => at(x - 1, 0),
                _ => (at(x - 1, y) + at(x, y - 1) - at(x - 1, y - 1)).clamp(0, 255),
            };
            out.push((at(x, y) - predictor) as u8);
        }
    }
    out
}

#[test]
fn a_lossy_webps_raw_alpha_is_unfiltered_by_each_filter() {
    // lossy_odd's picture, with an alpha chunk of each filter put before it.
    let file = data("webp/lossy_odd.webp");
    let vp8 = file.windows(4).position(|c| c == b"VP8 ").expect("a VP8 chunk");
    let picture = &file[vp8..];
    let (w, h) = (333usize, 177usize);
    let alpha: Vec<u8> = (0..w * h).map(|i| ((i % w) * 3 + (i / w) * 5 + (i * 7919) % 13) as u8).collect();
    for filter in 0..4u8 {
        let mut alph = vec![filter << 2];
        alph.extend(filtered(&alpha, w, filter));
        let mut body = b"WEBPVP8X".to_vec();
        body.extend_from_slice(&10u32.to_le_bytes());
        body.extend_from_slice(&[0x10, 0, 0, 0]);
        body.extend_from_slice(&((w - 1) as u32).to_le_bytes()[..3]);
        body.extend_from_slice(&((h - 1) as u32).to_le_bytes()[..3]);
        body.extend_from_slice(b"ALPH");
        body.extend_from_slice(&(alph.len() as u32).to_le_bytes());
        body.extend_from_slice(&alph);
        if alph.len() % 2 == 1 {
            body.push(0);
        }
        body.extend_from_slice(picture);
        let mut webp = b"RIFF".to_vec();
        webp.extend_from_slice(&(body.len() as u32).to_le_bytes());
        webp.extend(body);
        let image = decode_image(&webp, ImageRequestSize::original()).expect("decodes");
        let got: Vec<u8> = stored(&image).as_chunks::<4>().0.iter().map(|p| p[3]).collect();
        assert!(got == alpha, "filter {filter}");
        // Its colors image-webp's.
        let (_, _, want) = image_webp(&webp);
        assert!(stored(&image) == want, "filter {filter}: image-webp's pixels");
        same_as_scaled_down(&webp, &format!("raw alpha, filter {filter}"));
    }
}

// ---- HEIF and AVIF: the thumbnail a platform's decoder decodes in the picture's place -------------------------------

/// `tests/data/heif`: an 800 x 600 gradient written by libheif's heif-enc 1.23 (`-q 40`, with `-t 200`: a 200 x 150
/// thumbnail; HEVC, and AV1 with `-A`), and without a thumbnail.
#[test]
fn a_heifs_thumbnail_stands_in_for_it_where_it_is_big_enough() {
    for name in ["thumb.heic", "thumb.avif"] {
        let bytes = data(&format!("heif/{name}"));
        // 100 x 75 fits in 200 x 150: the thumbnail; the file the same but for its primary item and its reference.
        let t = heif_thumbnail(&bytes, ImageRequestSize::new(100, 100, false)).expect("the thumbnail");
        assert_eq!((t.width, t.height, t.full_width, t.full_height), (200, 150, 800, 600), "{name}");
        let changed: Vec<usize> = (0..bytes.len()).filter(|&i| bytes[i] != t.file[i]).collect();
        let pitm = bytes.windows(4).position(|w| w == b"pitm").expect("pitm") + 4;
        let thmb = bytes.windows(4).position(|w| w == b"thmb").expect("thmb");
        assert_eq!(t.file.len(), bytes.len());
        assert!(changed.iter().all(|&i| i == pitm + 5 || (thmb..thmb + 4).contains(&i)), "{name}: {changed:?}");
        assert_eq!(&t.file[thmb..thmb + 4], b"kzth");
        assert_eq!(u16::from_be_bytes([t.file[pitm + 4], t.file[pitm + 5]]), 2, "{name}: the thumbnail's item");
        // Its EXIF orientation still the picture's (none here), read from the file as it is.
        // Covering 200 x 100: the thumbnail is (200 x 150); 300 wide, or 160 high, it isn't.
        assert!(heif_thumbnail(&bytes, ImageRequestSize::new(200, 100, true)).is_some());
        assert!(heif_thumbnail(&bytes, ImageRequestSize::new(300, 0, false)).is_none());
        assert!(heif_thumbnail(&bytes, ImageRequestSize::new(0, 160, false)).is_none());
        // The whole picture asked for, none; nor of the file made (its primary item has no thumbnail).
        assert!(heif_thumbnail(&bytes, ImageRequestSize::original()).is_none());
        assert!(heif_thumbnail(&t.file, ImageRequestSize::new(10, 10, false)).is_none());
    }
    assert!(heif_thumbnail(&data("heif/plain.heic"), ImageRequestSize::new(10, 10, false)).is_none());
    assert!(heif_thumbnail(&data("webp/lossy_odd.webp"), ImageRequestSize::new(10, 10, false)).is_none());
}
