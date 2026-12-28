//! JPEGs decoded, whole and scaled down as they are (tests/data/jpeg: make.sh writes them).

use kompoz_graphics::*;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::{Duration, Instant};

fn data(name: &str) -> Vec<u8> {
    std::fs::read(format!("{}/tests/data/{name}", env!("CARGO_MANIFEST_DIR"))).unwrap()
}

fn whole(bytes: &[u8]) -> ImageBitmap {
    decode_image(bytes, ImageRequestSize::original()).unwrap()
}

/// `bytes` decoded to 1/`sample`, by averaging or in the decoder.
fn sampled(bytes: &[u8], (w, h): (i32, i32), sample: i32, in_decoder: bool) -> ImageBitmap {
    let size = ImageRequestSize::new(w / sample, h / sample, false).with_jpeg_dct_scaling(in_decoder);
    decode_image(bytes, size).unwrap()
}

/// FNV-1a.
fn hash(bytes: &[u8]) -> u64 {
    bytes.iter().fold(0xCBF2_9CE4_8422_2325, |h, &b| (h ^ b as u64).wrapping_mul(0x100_0000_01B3))
}

/// Each file with its pixels' hash. Those of zune-jpeg 0.5.15, KompozR's decoder before, but the files it can't decode
/// (`3x1`) or gets wrong (`scans`).
const FILES: [(&str, u64); 28] = [
    ("1x1", 0xB002_8228_F923_EC02),
    ("1x1_progressive", 0xB002_8228_F923_EC02),
    ("1x2", 0x00AD_5FAE_5F2D_0EEE),
    ("1x2_progressive", 0x00AD_5FAE_5F2D_0EEE),
    ("1x4", 0x3DCB_672A_C6BB_A684),
    ("1x4_progressive", 0x3DCB_672A_C6BB_A684),
    ("2x1", 0x654C_D67D_4030_0BAE),
    ("2x1_progressive", 0x654C_D67D_4030_0BAE),
    ("2x2", 0xD359_0C06_46B0_11FB),
    ("2x2_optimized", 0xD359_0C06_46B0_11FB),
    ("2x2_progressive", 0xD359_0C06_46B0_11FB),
    ("2x2_progressive_restart", 0xD359_0C06_46B0_11FB),
    ("2x2_restart", 0xD359_0C06_46B0_11FB),
    ("2x2_restart_row", 0xD359_0C06_46B0_11FB),
    ("2x2_scans", 0xD359_0C06_46B0_11FB),
    ("2x2_scans_restart", 0xD359_0C06_46B0_11FB),
    ("3x1", 0x49D8_8D62_6775_8034),
    ("3x1_progressive", 0x49D8_8D62_6775_8034),
    ("4x1", 0x6C4A_11AA_BFED_C2D4),
    ("4x1_progressive", 0x6C4A_11AA_BFED_C2D4),
    ("big_progressive", 0x8C5D_4A2C_1699_6613),
    ("cmyk", 0x0BA9_CB33_B95E_220F),
    ("cmyk_progressive", 0x5791_AE0B_05CA_647D),
    ("gray", 0xD29B_7D18_180A_0AF6),
    ("gray_progressive", 0xD29B_7D18_180A_0AF6),
    ("mixed", 0xFE97_DAE6_23B6_BCE5),
    ("rgb", 0xF25D_2F17_17A0_8890),
    ("tables_16_bit", 0x5BD5_6F8B_4451_9938),
];

fn file(name: &str) -> Vec<u8> {
    data(&format!("jpeg/{name}.jpg"))
}

/// The same as `cmyk`, but its CMY taken for YCbCr.
fn ycck() -> Vec<u8> {
    let mut bytes = file("cmyk");
    let adobe = bytes.windows(5).position(|w| w == b"Adobe").unwrap();
    bytes[adobe + 11] = 2;
    bytes
}

/// Every kind of JPEG gives its pixels, the same on every processor: vectors or not, one thread or several.
#[test]
fn every_kind_of_jpeg_decodes_to_its_pixels() {
    let mut wrong = Vec::new();
    for (name, expected) in FILES {
        let image = whole(&file(name));
        let size = if name == "big_progressive" { (2304, 2000) } else { (59, 43) };
        assert_eq!((image.width(), image.height()), size, "{name}");
        if hash(&image.pixels()) != expected {
            wrong.push(format!("(\"{name}\", {:#018X})", hash(&image.pixels())));
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
    // The same coefficients in another order: the same pixels.
    let pixels = whole(&file("2x2")).pixels();
    for same in ["2x2_optimized", "2x2_progressive", "2x2_progressive_restart", "2x2_restart", "2x2_restart_row"] {
        assert!(whole(&file(same)).pixels() == pixels, "{same}");
    }
    for same in ["2x2_scans", "2x2_scans_restart"] {
        assert!(whole(&file(same)).pixels() == pixels, "{same}");
    }
}

/// Scaled down in the decoder: as big as by averaging the whole picture, and close to it: 32 at most (where colors
/// change at once; chroma sampled 3 to 1 is furthest off), 2 on average (4 at 1/16: the last column and row of 1/8,
/// which stand for fewer pixels, count as much as the others).
#[test]
fn jpegs_scaled_down_in_the_decoder_are_as_big_and_about_the_same() {
    let files = FILES.iter().map(|f| (f.0, file(f.0))).chain([("ycck", ycck())]);
    for (name, bytes) in files {
        let image = whole(&bytes);
        let full = (image.width(), image.height());
        for sample in [2, 4, 8, 16] {
            let (a, b) = (sampled(&bytes, full, sample, false), sampled(&bytes, full, sample, true));
            let size = ((full.0 as u32).div_ceil(sample as u32), (full.1 as u32).div_ceil(sample as u32));
            assert_eq!((a.width() as u32, a.height() as u32), size, "{name} 1/{sample}");
            assert_eq!((b.width() as u32, b.height() as u32), size, "{name} 1/{sample}");
            let (a, b) = (a.pixels(), b.pixels());
            let most = a.iter().zip(b.iter()).map(|(a, b)| a.abs_diff(*b)).max().unwrap();
            let mean = a.iter().zip(b.iter()).map(|(a, b)| a.abs_diff(*b) as f64).sum::<f64>() / a.len() as f64;
            assert!(
                most <= 32 && mean <= if sample > 8 { 4.0 } else { 2.0 },
                "{name} 1/{sample}: {most} at most, {mean:.2} on average"
            );
        }
    }
}

/// The size chosen is the one averaging has: the smallest of 1/1, 1/2, 1/4, ... still as big as asked for, or as small
/// as `max_width` x `max_height` wants; a picture its EXIF orientation turns by its size as shown.
#[test]
fn the_size_is_chosen_as_without_scaling_in_the_decoder() {
    let bytes = file("2x2");
    for (w, h) in [(0, 0), (59, 43), (30, 22), (29, 21), (15, 0), (14, 10), (0, 5), (7, 5), (3, 3), (1, 1), (100, 3)] {
        for fill in [false, true] {
            for max in [4096, 40, 9, 0] {
                let size = ImageRequestSize::new(w, h, fill).with_max_size(max, max);
                let a = decode_image(&bytes, size).unwrap();
                let b = decode_image(&bytes, size.with_jpeg_dct_scaling(true)).unwrap();
                assert_eq!((a.width(), a.height()), (b.width(), b.height()), "{size:?}");
                if a.width() == 59 {
                    assert!(a.pixels() == b.pixels(), "{size:?}"); // (Not scaled down: the same.)
                }
            }
        }
    }
    // Stored 16 x 8, red left and blue right, shown turned a quarter clockwise: 8 x 16, red above blue.
    let bytes = data("rotated.jpg");
    for (size, shown) in [((8, 16), (8, 16)), ((4, 8), (4, 8)), ((2, 4), (2, 4)), ((1, 2), (1, 2)), ((8, 8), (8, 16))] {
        let size = ImageRequestSize::new(size.0, size.1, true).with_jpeg_dct_scaling(true);
        let image = decode_image_oriented(&bytes, size, ExifOrientationPolicy::RespectAll).unwrap();
        assert_eq!((image.width(), image.height()), shown);
        let pixels = image.pixels();
        let (first, last) = (&pixels[..4], &pixels[pixels.len() - 4..]);
        assert!(first[0] > 150 && first[2] < 100 && last[0] < 100 && last[2] > 150, "{first:?} {last:?}");
    }
}

/// A picture big enough for several threads (a row of units repeated, restart markers between): its pixels are those of
/// a small one's, which one thread decodes.
#[test]
fn threads_give_the_pixels_one_does() {
    let (w, h) = (2048usize, 16usize);
    let rgba: Vec<u8> =
        (0..w * h).flat_map(|i| [(i % w / 8) as u8, (i / w * 15) as u8, (i % 251) as u8, 255]).collect();
    let one = encode_jpeg(w as i32, h as i32, &rgba, 90).unwrap();
    let at = |code: u8| one.windows(2).position(|m| m == [0xFF, code]).unwrap();
    let (sof, sos) = (at(0xC0), at(0xDA));
    let data = &one[sos + 14..one.len() - 2];
    let repeated = |rows: usize| {
        let mut bytes = one[..sos].to_vec();
        bytes[sof + 5..sof + 7].copy_from_slice(&(rows as u16 * 16).to_be_bytes());
        bytes.extend([0xFF, 0xDD, 0, 4, 0, 128]); // (Units in a row.)
        bytes.extend(&one[sos..sos + 14]);
        for row in 0..rows {
            bytes.extend(data);
            bytes.extend([0xFF, if row + 1 == rows { 0xD9 } else { 0xD0 + (row % 8) as u8 }]);
        }
        bytes
    };
    for sample in [1, 2, 4, 8] {
        let decoded = |rows: usize| {
            let size = ImageRequestSize::new(w as i32 / sample, 0, false).with_jpeg_dct_scaling(true);
            let image = decode_image(&repeated(rows), size).unwrap();
            assert_eq!((image.width(), image.height()), (w as i32 / sample, rows as i32 * 16 / sample));
            image.pixels().as_ref().clone()
        };
        let (small, big) = (decoded(3), decoded(150));
        let row = small.len() / 3;
        assert!(big[..row] == small[..row] && big[149 * row..] == small[2 * row..], "1/{sample}");
        assert!(big[row..149 * row].chunks(row).all(|r| *r == small[row..2 * row]), "1/{sample}");
    }
    // Averaged as the threads' bands of rows are made (a band ending inside the rows an output row averages, its
    // chroma's last row waiting for the next band's): the whole picture scaled down, to the bit.
    let big = repeated(150);
    let whole = whole(&big);
    // (At 1/1024 an output row averages the rows of several bands.)
    for sample in [2, 4, 8, 16, 64, 1024] {
        let image = decode_image(&big, ImageRequestSize::new(w as i32 / sample, 0, false)).unwrap();
        let reference = scale_down(&whole, sample);
        assert_eq!((image.width(), image.height()), (reference.width(), reference.height()), "1/{sample}");
        assert!(image.pixels() == reference.pixels(), "1/{sample}");
    }
}

/// Files some programs write: no Huffman tables (motion JPEG's frames: the standard's are meant), bytes after the end,
/// fill bytes before markers, no end.
#[test]
fn odd_files_decode() {
    let bytes = file("2x2");
    let pixels = whole(&bytes).pixels();
    let mut bare = bytes[..2].to_vec();
    let mut filled = bytes[..2].to_vec();
    let mut at = 2;
    loop {
        let code = bytes[at + 1];
        let end = at + 2 + u16::from_be_bytes([bytes[at + 2], bytes[at + 3]]) as usize;
        if code != 0xC4 {
            bare.extend(&bytes[at..end]);
        }
        filled.extend([0xFF, 0xFF]);
        filled.extend(&bytes[at..end]);
        at = end;
        if code == 0xDA {
            break;
        }
    }
    bare.extend(&bytes[at..]);
    filled.extend(&bytes[at..]);
    let trailing = [&bytes[..], b"something else", &bytes].concat();
    let endless = bytes[..bytes.len() - 2].to_vec();
    for (what, bytes) in [("bare", bare), ("filled", filled), ("trailing", trailing), ("endless", endless)] {
        assert!(whole(&bytes).pixels() == pixels, "{what}");
    }
}

/// A file cut short is right up to there and gray after; a mistake in one with restart markers is over at the next.
#[test]
fn damaged_files_give_what_can_be_read() {
    let bytes = file("2x2");
    let (full, cut) = (whole(&bytes).pixels(), whole(&bytes[..bytes.len() - 250]).pixels());
    let row = 59 * 4;
    assert!(cut[..8 * row] == full[..8 * row]);
    assert!(cut[42 * row..].as_chunks::<4>().0.iter().all(|p| *p == [128, 128, 128, 255]));
    // (Each row of units after its own marker; the second one's data made all ones: no code.)
    let mut bytes = file("2x2_restart_row");
    let markers: Vec<usize> =
        (0..bytes.len() - 1).filter(|&i| bytes[i] == 0xFF && (0xD0..0xD8).contains(&bytes[i + 1])).collect();
    assert_eq!(markers.len(), 2);
    for pair in bytes[markers[0] + 2..markers[1] - 1].as_chunks_mut::<2>().0 {
        *pair = [0xFF, 0];
    }
    let damaged = whole(&bytes).pixels();
    assert!(damaged[..15 * row] == full[..15 * row] && damaged[20 * row..28 * row] != full[20 * row..28 * row]);
    assert!(damaged[33 * row..] == full[33 * row..]);
}

static PANICS: AtomicUsize = AtomicUsize::new(0);

/// Whatever the bytes, decoding neither panics (the decoder catching it or not) nor takes long.
#[test]
fn hostile_files_neither_panic_nor_take_long() {
    let before = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        PANICS.fetch_add(info.location().is_some_and(|l| l.file().contains("jpeg/")) as usize, Ordering::Relaxed);
        before(info);
    }));
    let mut seed = 0x2545_F491_4F6C_DD1Du64;
    let mut random = move |n: usize| {
        seed ^= seed << 13;
        seed ^= seed >> 7;
        seed ^= seed << 17;
        (seed >> 11) as usize % n
    };
    let decode = |bytes: &[u8], sample: i32| {
        let start = Instant::now();
        let size = ImageRequestSize::new(60 / sample, 44 / sample, false).with_jpeg_dct_scaling(sample > 1);
        let _ = decode_image(bytes, size.with_max_size(0, 0));
        assert!(start.elapsed() < Duration::from_secs(20));
    };
    let files: Vec<_> = FILES.iter().filter(|f| f.0 != "big_progressive").map(|f| file(f.0)).collect();
    for round in 0..4000 {
        let mut bytes = files[round % files.len()].clone();
        // The picture's size left alone (a big one takes its memory), or there are too many to try.
        let sof = bytes.windows(2).position(|m| m[0] == 0xFF && (0xC0..=0xC2).contains(&m[1])).unwrap();
        let size: [u8; 4] = bytes[sof + 5..sof + 9].try_into().unwrap();
        match round / files.len() % 4 {
            0 => bytes.truncate(random(bytes.len())),
            1 => (0..1 + random(4)).for_each(|_| *bytes.iter_mut().nth_back(random(400)).unwrap() = random(256) as u8),
            2 => {
                // Part of another file put in, or left out.
                let other = &files[random(files.len())];
                let (from, to) = (random(other.len() - 100), random(bytes.len() - 100));
                bytes.splice(to..to + random(100), other[from..from + random(100)].iter().copied());
            }
            _ => {
                for _ in 0..1 + random(6) {
                    let at = random(bytes.len());
                    bytes[at] = random(256) as u8;
                }
            }
        }
        if let Some(sof) = bytes.windows(2).position(|m| m[0] == 0xFF && (0xC0..=0xC2).contains(&m[1]))
            && let Some(place) = bytes.get_mut(sof + 5..sof + 9)
        {
            place.copy_from_slice(&size);
        }
        decode(&bytes, 1 << random(4));
    }
    // A big picture with hardly any data, a scan for it again and again; no size at all; the biggest.
    for name in ["2x2", "2x2_progressive", "2x2_scans", "2x2_restart"] {
        let bytes = file(name);
        let sof = bytes.windows(2).position(|m| m[0] == 0xFF && (0xC0..=0xC2).contains(&m[1])).unwrap();
        let sos = bytes.windows(2).position(|m| m == [0xFF, 0xDA]).unwrap();
        for size in [[0x0B, 0xB8, 0x0B, 0xB8], [0, 0, 0, 59], [0, 43, 0, 0], [0xFF; 4]] {
            let mut bytes = bytes.clone();
            bytes[sof + 5..sof + 9].copy_from_slice(&size);
            let scans = bytes[sos..bytes.len() - 2].repeat(300);
            bytes.splice(sos.., scans);
            decode(&bytes, 1);
            decode(&bytes, 4);
            if size[0] != 0x0B {
                assert!(decode_image(&bytes, ImageRequestSize::original()).is_none(), "{name} {size:?}");
            }
        }
    }
    assert_eq!(PANICS.load(Ordering::Relaxed), 0);
}
