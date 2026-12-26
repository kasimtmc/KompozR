//! A picture decoded smaller never holds itself whole (stage 19 WP-K; JPEG, GIF and BMP since stage 20): the most
//! memory in use at once while a big PNG, WebP, JPEG, GIF or BMP is decoded to 1/8 is a small part of what its pixels
//! take, where decoding it whole takes more than them.
//! (A test binary of its own: its allocator counts what this thread has, the one test there is.)

use kompoz_graphics::{ImageRequestSize, decode_image};
use std::alloc::{GlobalAlloc, Layout, System};
use std::cell::Cell;
use std::time::Instant;

struct Counting;

kompoz_runtime::tls::thread_local! {
    /// (in use, the most in use) by this thread's allocations, while counted
    static COUNTED: Cell<Option<(usize, usize)>> = const { Cell::new(None) };
}

fn count(add: isize) {
    let _ = COUNTED.try_with(|c| {
        if let Some((now, most)) = c.get() {
            let now = (now as isize + add).max(0) as usize;
            c.set(Some((now, most.max(now))));
        }
    });
}

unsafe impl GlobalAlloc for Counting {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        count(layout.size() as isize);
        unsafe { System.alloc(layout) }
    }
    unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
        count(-(layout.size() as isize));
        unsafe { System.dealloc(ptr, layout) }
    }
    unsafe fn alloc_zeroed(&self, layout: Layout) -> *mut u8 {
        count(layout.size() as isize);
        unsafe { System.alloc_zeroed(layout) }
    }
    unsafe fn realloc(&self, ptr: *mut u8, layout: Layout, new_size: usize) -> *mut u8 {
        count(new_size as isize - layout.size() as isize);
        unsafe { System.realloc(ptr, layout, new_size) }
    }
}

#[global_allocator]
static ALLOCATOR: Counting = Counting;

/// The most bytes this thread had allocated at once while `f` ran (beyond what it had before), and how long it took.
fn peak<T>(f: impl FnOnce() -> T) -> (usize, f64, T) {
    COUNTED.with(|c| c.set(Some((0, 0))));
    let start = Instant::now();
    let out = f();
    let seconds = start.elapsed().as_secs_f64();
    let most = COUNTED.with(|c| c.take()).map_or(0, |(_, most)| most);
    (most, seconds, out)
}

/// A big PNG (RGBA, `w` x `h`, smooth: small to store), interlaced or not.
fn big_png(w: usize, h: usize, interlaced: bool) -> Vec<u8> {
    let rgba: Vec<u8> = (0..w * h)
        .flat_map(|i| {
            let (x, y) = (i % w, i / w);
            [(x / 12) as u8, (y / 8) as u8, ((x + y) / 20) as u8, 255 - (x / 16) as u8]
        })
        .collect();
    let bytes = kompoz_graphics::encode_png(w as i32, h as i32, &rgba).expect("a PNG");
    if !interlaced {
        return bytes;
    }
    // Interlaced: the same pixels Adam7's way, written as stored blocks.
    let mut raw = Vec::new();
    for (x0, y0, dx, dy) in
        [(0, 0, 8, 8), (4, 0, 8, 8), (0, 4, 4, 8), (2, 0, 4, 4), (0, 2, 2, 4), (1, 0, 2, 2), (0, 1, 1, 2)]
    {
        for y in (y0..h).step_by(dy) {
            raw.push(0);
            for x in (x0..w).step_by(dx) {
                raw.extend_from_slice(&rgba[(y * w + x) * 4..(y * w + x) * 4 + 4]);
            }
        }
    }
    let mut z = vec![0x78, 0x01];
    let blocks: Vec<&[u8]> = raw.chunks(65535).collect();
    for (i, block) in blocks.iter().enumerate() {
        z.push((i + 1 == blocks.len()) as u8);
        z.extend_from_slice(&(block.len() as u16).to_le_bytes());
        z.extend_from_slice(&(!(block.len() as u16)).to_le_bytes());
        z.extend_from_slice(block);
    }
    let (mut a, mut b) = (1u32, 0u32);
    for &x in &raw {
        a = (a + x as u32) % 65521;
        b = (b + a) % 65521;
    }
    z.extend_from_slice(&(b << 16 | a).to_be_bytes());
    let crc = |bytes: &[u8]| {
        let mut c = !0u32;
        for &b in bytes {
            c ^= b as u32;
            for _ in 0..8 {
                c = if c & 1 != 0 { 0xEDB8_8320 ^ (c >> 1) } else { c >> 1 };
            }
        }
        !c
    };
    let mut out = b"\x89PNG\r\n\x1a\n".to_vec();
    for (kind, body) in [
        (
            *b"IHDR",
            [(w as u32).to_be_bytes(), (h as u32).to_be_bytes()].concat().into_iter().chain([8, 6, 0, 0, 1]).collect(),
        ),
        (*b"IDAT", z),
        (*b"IEND", Vec::new()),
    ] {
        out.extend_from_slice(&(body.len() as u32).to_be_bytes());
        let typed: Vec<u8> = kind.iter().copied().chain(body).collect();
        out.extend_from_slice(&typed);
        out.extend_from_slice(&crc(&typed).to_be_bytes());
    }
    out
}

/// A big BMP (24 bits, `w` x `h`, the bottom row first).
fn big_bmp(w: usize, h: usize) -> Vec<u8> {
    let stride = (w * 3).div_ceil(4) * 4;
    let mut out = b"BM".to_vec();
    for v in [54 + (stride * h) as u32, 0, 54, 40, w as u32, h as u32] {
        out.extend_from_slice(&v.to_le_bytes());
    }
    out.extend_from_slice(&[1, 0, 24, 0]);
    out.extend_from_slice(&[0; 24]);
    for y in (0..h).rev() {
        let row = out.len();
        out.extend((0..w).flat_map(|x| [(x / 12) as u8, (y / 8) as u8, ((x + y) / 20) as u8]));
        out.resize(row + stride, 0);
    }
    out
}

/// A big GIF (`w` x `h`, interlaced or not, of 256 grays): each index a code of its own, the table cleared before it
/// grows past 9 bits.
fn big_gif(w: usize, h: usize, interlaced: bool) -> Vec<u8> {
    let mut out = b"GIF89a".to_vec();
    out.extend_from_slice(&(w as u16).to_le_bytes());
    out.extend_from_slice(&(h as u16).to_le_bytes());
    out.extend_from_slice(&[0xF7, 0, 0]);
    out.extend((0..=255u8).flat_map(|i| [i, i, i]));
    out.extend_from_slice(&[0x2C, 0, 0, 0, 0]);
    out.extend_from_slice(&(w as u16).to_le_bytes());
    out.extend_from_slice(&(h as u16).to_le_bytes());
    out.extend_from_slice(&[(interlaced as u8) << 6, 8]);
    let rows: Vec<usize> = if interlaced {
        [(0, 8), (4, 8), (2, 4), (1, 2)].iter().flat_map(|&(first, step)| (first..h).step_by(step)).collect()
    } else {
        (0..h).collect()
    };
    let (mut bits, mut count, mut data) = (0u64, 0u32, Vec::new());
    let mut put = |code: u64| {
        bits |= code << count;
        count += 9;
        while count >= 8 {
            data.push(bits as u8);
            bits >>= 8;
            count -= 8;
        }
    };
    let mut n = 0;
    for y in rows {
        for x in 0..w {
            if n % 250 == 0 {
                put(256);
            }
            put(((x / 12 + y / 8) % 256) as u64);
            n += 1;
        }
    }
    put(257);
    put(0);
    for block in data.chunks(255) {
        out.push(block.len() as u8);
        out.extend_from_slice(block);
    }
    out.extend_from_slice(&[0, 0x3B]);
    out
}

/// A big JPEG (baseline, 4:2:0).
fn big_jpeg(w: usize, h: usize) -> Vec<u8> {
    let rgba: Vec<u8> = (0..w * h)
        .flat_map(|i| {
            let (x, y) = (i % w, i / w);
            [(x / 12) as u8, (y / 8) as u8, ((x + y) / 20) as u8, 255]
        })
        .collect();
    kompoz_graphics::encode_jpeg(w as i32, h as i32, &rgba, 90).expect("a JPEG")
}

#[test]
fn a_big_picture_decoded_smaller_is_never_held_whole() {
    let (w, h) = (3000usize, 2000usize);
    let whole_pixels = w * h * 4; // 24 MB
    let webp = std::fs::read(format!("{}/tests/data/webp/lossy_big.webp", env!("CARGO_MANIFEST_DIR"))).expect("a file");
    let cases = [
        ("PNG", big_png(w, h, false)),
        ("interlaced PNG", big_png(w, h, true)),
        ("lossy WebP", webp),
        ("JPEG", big_jpeg(w, h)),
        ("GIF", big_gif(w, h, false)),
        ("interlaced GIF", big_gif(w, h, true)),
        ("BMP", big_bmp(w, h)),
    ];
    let mut notes = Vec::new();
    for (name, bytes) in &cases {
        let eighth = ImageRequestSize::new((w / 8) as i32, 0, false);
        let (small_peak, small_time, small) = peak(|| decode_image(bytes, eighth).expect("decodes"));
        let (whole_peak, whole_time, whole) =
            peak(|| decode_image(bytes, ImageRequestSize::original()).expect("decodes"));
        assert_eq!((small.width(), small.height()), (375, 250), "{name}");
        assert_eq!((whole.width(), whole.height()), (3000, 2000), "{name}");
        // Its output (375 x 250 RGBA, 375 KB) and the decoder's working rows; an interlaced PNG's sums of each output
        // pixel (16 bytes each) too: within 4 MB, a sixth of the whole picture's pixels.
        assert!(small_peak < 4 << 20, "{name}: {small_peak} bytes at once to decode it to 1/8");
        assert!(whole_peak >= whole_pixels, "{name}: {whole_peak} bytes at once to decode it whole");
        // (Times: the best of three, the machine being shared; whole then averaged: what it took before.)
        let best = |f: &dyn Fn()| {
            (0..3)
                .map(|_| {
                    let start = Instant::now();
                    f();
                    start.elapsed().as_secs_f64()
                })
                .fold(f64::MAX, f64::min)
        };
        let small_time = small_time.min(best(&|| drop(decode_image(bytes, eighth))));
        let whole_time = whole_time.min(best(&|| drop(decode_image(bytes, ImageRequestSize::original()))));
        let scaled_time = best(&|| drop(kompoz_graphics::scale_down(&whole, 8)));
        notes.push(format!(
            "{name} 3000x2000: 1/8 peak {:.1} MB {:.0} ms; whole peak {:.1} MB {:.0} ms (+ {:.0} ms to average it)",
            small_peak as f64 / 1e6,
            small_time * 1e3,
            whole_peak as f64 / 1e6,
            whole_time * 1e3,
            scaled_time * 1e3
        ));
    }
    // What decoding a WebP took before (image-webp's decoder, the whole frame at once, then averaged).
    let webp = &cases[2].1;
    let (before_peak, _, _) = peak(|| image_webp_whole(webp));
    let before = (0..3)
        .map(|_| {
            let start = Instant::now();
            image_webp_whole(webp);
            start.elapsed().as_secs_f64()
        })
        .fold(f64::MAX, f64::min);
    notes.push(format!(
        "lossy WebP before (image-webp whole): peak {:.1} MB {:.0} ms",
        before_peak as f64 / 1e6,
        before * 1e3
    ));
    // (`cargo test --release -p kompoz-graphics --test downscale_memory -- --nocapture`: the progress notes' numbers)
    for note in notes {
        println!("{note}");
    }
}

/// A WebP decoded whole by image-webp, as KompozR did before.
fn image_webp_whole(bytes: &[u8]) -> Vec<u8> {
    let mut decoder = image_webp::WebPDecoder::new(std::io::Cursor::new(bytes)).expect("a WebP");
    let mut buffer = vec![0u8; decoder.output_buffer_size().expect("a size")];
    decoder.read_image(&mut buffer).expect("decodes");
    buffer
}
