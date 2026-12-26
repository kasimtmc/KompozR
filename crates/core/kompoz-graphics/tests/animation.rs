//! Animated GIFs and WebPs, written here, read frame by frame against the pixels they must give.

use kompoz_graphics::*;
use std::time::Duration;

const CLEAR: [u8; 4] = [0; 4];
const RED: [u8; 4] = [255, 0, 0, 255];
const GREEN: [u8; 4] = [0, 255, 0, 255];
const BLUE: [u8; 4] = [0, 0, 255, 255];
const WHITE: [u8; 4] = [255, 255, 255, 255];

// ---- A GIF writer -------------------------------------------------------------------------------------------------

/// Color indices as LZW sub-blocks (a real encoder's: the table filled, then cleared, or left full if `defer`).
fn lzw(min_size: u8, pixels: &[u8], defer: bool) -> Vec<u8> {
    let (clear, end) = (1u32 << min_size, (1u32 << min_size) + 1);
    let (mut bits, mut count, mut bytes) = (0u64, 0u32, Vec::new());
    let mut put = |code: u32, size: u32| {
        bits |= (code as u64) << count;
        count += size;
        while count >= 8 {
            bytes.push(bits as u8);
            bits >>= 8;
            count -= 8;
        }
    };
    let mut table = std::collections::HashMap::new();
    let (mut size, mut next) = (min_size as u32 + 1, end + 1);
    put(clear, size);
    let mut current: Option<u32> = None;
    for &p in pixels {
        let Some(code) = current else {
            current = Some(p as u32);
            continue;
        };
        if let Some(&longer) = table.get(&(code, p)) {
            current = Some(longer);
            continue;
        }
        put(code, size);
        current = Some(p as u32);
        if next < 4096 {
            table.insert((code, p), next);
            next += 1;
            if next > 1 << size && size < 12 {
                size += 1;
            }
        } else if !defer {
            put(clear, size);
            table.clear();
            (size, next) = (min_size as u32 + 1, end + 1);
        }
    }
    if let Some(code) = current {
        put(code, size);
        // (the decoder adds a string for this one too)
        if next == 1 << size && size < 12 {
            size += 1;
        }
    }
    put(end, size);
    put(0, 7);
    let mut out = vec![min_size];
    for block in bytes.chunks(255) {
        out.push(block.len() as u8);
        out.extend_from_slice(block);
    }
    out.push(0);
    out
}

#[derive(Clone)]
struct GifFrame {
    rect: [u16; 4],
    pixels: Vec<u8>,
    delay: u16,
    disposal: u8,
    transparent: Option<u8>,
    interlaced: bool,
    palette: Option<Vec<[u8; 3]>>,
}

fn frame(rect: [u16; 4], index: u8) -> GifFrame {
    let pixels = vec![index; rect[2] as usize * rect[3] as usize];
    GifFrame { rect, pixels, delay: 5, disposal: 1, transparent: None, interlaced: false, palette: None }
}

/// Red, green, blue, white.
fn gif(width: u16, height: u16, loops: Option<u16>, frames: &[GifFrame]) -> Vec<u8> {
    let mut b = b"GIF89a".to_vec();
    b.extend(width.to_le_bytes());
    b.extend(height.to_le_bytes());
    b.extend([0x81, 1, 0]); // (4 colors; the background green, which nothing may show)
    b.extend([255, 0, 0, 0, 255, 0, 0, 0, 255, 255, 255, 255]);
    if let Some(n) = loops {
        b.extend(b"\x21\xFF\x0BNETSCAPE2.0\x03\x01");
        b.extend(n.to_le_bytes());
        b.push(0);
    }
    for f in frames {
        b.extend([0x21, 0xF9, 4, f.disposal << 2 | f.transparent.is_some() as u8]);
        b.extend(f.delay.to_le_bytes());
        b.extend([f.transparent.unwrap_or(0), 0, 0x2C]);
        f.rect.iter().for_each(|v| b.extend(v.to_le_bytes()));
        let bits = f.palette.as_ref().map_or(2, |p| p.len().next_power_of_two().ilog2().max(1));
        b.push((f.interlaced as u8) << 6 | f.palette.as_ref().map_or(0, |_| 0x80 | (bits as u8 - 1)));
        if let Some(p) = &f.palette {
            b.extend(p.iter().flatten());
            b.resize(b.len() + ((1 << bits) - p.len()) * 3, 0);
        }
        b.extend(lzw(bits.max(2) as u8, &f.pixels, false));
    }
    b.push(0x3B);
    b
}

// ---- A WebP writer ------------------------------------------------------------------------------------------------

fn chunk(kind: &[u8; 4], content: &[u8]) -> Vec<u8> {
    let mut c = kind.to_vec();
    c.extend((content.len() as u32).to_le_bytes());
    c.extend(content);
    c.resize(c.len().next_multiple_of(2), 0);
    c
}

struct WebPFrame {
    /// Its offsets are even.
    rect: [u32; 4],
    color: [u8; 4],
    millis: u32,
    blend: bool,
    dispose: bool,
}

/// The picture's chunk of a lossless WebP of one color.
fn vp8l(width: u32, height: u32, color: [u8; 4]) -> Vec<u8> {
    let rgba: Vec<u8> = color.repeat((width * height) as usize);
    let mut file = Vec::new();
    image_webp::WebPEncoder::new(&mut file).encode(&rgba, width, height, image_webp::ColorType::Rgba8).unwrap();
    assert_eq!(&file[12..16], b"VP8L");
    file[12..].to_vec()
}

fn riff(chunks: &[u8]) -> Vec<u8> {
    let mut file = chunk(b"RIFF", &[b"WEBP", chunks].concat());
    file.truncate(12 + chunks.len());
    file
}

/// `extra`: chunks before the animation's.
fn webp(width: u32, height: u32, loops: u16, extra: &[u8], frames: &[WebPFrame]) -> Vec<u8> {
    let le24 = |v: u32| v.to_le_bytes()[..3].to_vec();
    let mut chunks = chunk(b"VP8X", &[vec![0x12, 0, 0, 0], le24(width - 1), le24(height - 1)].concat());
    chunks.extend(extra);
    let [low, high] = loops.to_le_bytes();
    chunks.extend(chunk(b"ANIM", &[0, 255, 0, 255, low, high]));
    for f in frames {
        let [x, y, w, h] = f.rect;
        let mut content = [le24(x / 2), le24(y / 2), le24(w - 1), le24(h - 1), le24(f.millis)].concat();
        content.push((!f.blend as u8) << 1 | f.dispose as u8);
        content.extend(vp8l(w, h, f.color));
        chunks.extend(chunk(b"ANMF", &content));
    }
    riff(&chunks)
}

// ---- Reading ------------------------------------------------------------------------------------------------------

fn animated() -> ImageRequestSize {
    ImageRequestSize::default().with_allow_animation(true)
}

fn animation(file: &[u8]) -> ImageAnimation {
    decode_image(file, animated()).expect("it decodes").animation().expect("animated")
}

fn pixels(image: &RgbaImage) -> Vec<[u8; 4]> {
    image.rgba.as_chunks::<4>().0.to_vec()
}

fn all_frames(animation: &ImageAnimation) -> Vec<Vec<[u8; 4]>> {
    let mut frames = animation.frames();
    std::iter::from_fn(|| frames.next_frame()).map(|f| pixels(&f)).collect()
}

/// A picture drawn with letters.
fn drawn(rows: &[&str]) -> Vec<[u8; 4]> {
    let color = |c| match c {
        'r' => RED,
        'g' => GREEN,
        'b' => BLUE,
        'w' => WHITE,
        _ => CLEAR,
    };
    rows.iter().flat_map(|r| r.chars().map(color)).collect()
}

#[test]
fn a_gifs_frames_are_disposed_of_as_they_say() {
    let mut frames = vec![
        frame([0, 0, 4, 2], 0),
        frame([1, 0, 2, 1], 1), // kept
        frame([0, 1, 2, 1], 2), // then cleared
        frame([2, 0, 2, 2], 3), // then what was there
        frame([0, 0, 1, 1], 2),
        frame([2, 0, 2, 2], 1), // its left column see-through
    ];
    frames[2].disposal = 2;
    frames[3].disposal = 3;
    frames[5].transparent = Some(0);
    frames[5].pixels = vec![0, 1, 0, 1];
    let file = gif(4, 2, Some(0), &frames);
    let want = [
        drawn(&["rrrr", "rrrr"]),
        drawn(&["rggr", "rrrr"]),
        drawn(&["rggr", "bbrr"]),
        drawn(&["rgww", "..ww"]),
        drawn(&["bggr", "..rr"]),
        drawn(&["bggg", "..rg"]),
    ];
    let a = animation(&file);
    assert_eq!(all_frames(&a), want);
    assert_eq!((a.frame_count(), a.repeat_count()), (6, -1));
    // The bitmap is the first; without animation there is nothing else.
    let still = decode_image(&file, ImageRequestSize::default()).unwrap();
    assert!(still.animation().is_none());
    assert_eq!(still.pixels().as_chunks::<4>().0, want[0]);
    // From the first again: nothing of the last one left.
    let mut again = a.frames();
    while again.skip_frame() {}
    assert!(again.restart());
    assert_eq!(want.each_ref().map(|_| pixels(&again.next_frame().unwrap())), want);
    assert!(again.next_frame().is_none());
}

#[test]
fn a_first_frame_that_goes_leaves_nothing() {
    for disposal in [2, 3, 4] {
        let mut frames = [frame([1, 0, 1, 1], 0), frame([0, 0, 1, 1], 1)];
        frames[0].disposal = disposal;
        let want = [drawn(&[".r."]), drawn(&["g.."])];
        assert_eq!(all_frames(&animation(&gif(3, 1, None, &frames))), want, "{disposal}");
    }
}

#[test]
fn durations_and_loops_are_as_browsers_take_them() {
    let frames: Vec<_> = [0, 1, 2, 50].map(|delay| GifFrame { delay, ..frame([0, 0, 1, 1], 0) }).into();
    let a = animation(&gif(1, 1, None, &frames));
    assert_eq!([0, 1, 2, 3].map(|i| a.frame_duration(i).as_millis()), [100, 100, 20, 500]);
    assert_eq!(a.frame_duration(4), Duration::ZERO);
    let gif_repeats = |loops| animation(&gif(1, 1, loops, &frames)).repeat_count();
    assert_eq!([None, Some(0), Some(1), Some(65535)].map(gif_repeats), [0, -1, 1, 65535]);

    let frames =
        [0, 10, 11].map(|millis| WebPFrame { rect: [0, 0, 1, 1], color: RED, millis, blend: false, dispose: false });
    let a = animation(&webp(1, 1, 0, &[], &frames));
    assert_eq!([0, 1, 2].map(|i| a.frame_duration(i).as_millis()), [100, 100, 11]);
    // (a WebP says how many times it is played, a GIF how many times again)
    assert_eq!([0, 1, 5].map(|n| animation(&webp(1, 1, n, &[], &frames)).repeat_count()), [-1, 0, 4]);
}

#[test]
fn every_code_size_interlacing_and_local_colors_are_read() {
    let (w, h) = (61u16, 83u16);
    let mut seed = 7u32;
    let mut random = move || {
        seed = seed.wrapping_mul(1_103_515_245).wrapping_add(12345);
        (seed >> 16) as u8
    };
    for colors in [2usize, 3, 16, 100, 256] {
        for interlaced in [false, true] {
            let palette: Vec<[u8; 3]> = (0..colors).map(|_| [random(), random(), random()]).collect();
            // (noise fills the table of codes; runs use the code just made)
            let shown: Vec<u8> = (0..w as usize * h as usize)
                .map(|i| if i % 1000 < 300 { 1 } else { (random() as usize % colors) as u8 })
                .collect();
            let rows: Vec<&[u8]> = shown.chunks(w as usize).collect();
            let order: Vec<usize> = if interlaced {
                [(0, 8), (4, 8), (2, 4), (1, 2)].iter().flat_map(|&(s, n)| (s..h as usize).step_by(n)).collect()
            } else {
                (0..h as usize).collect()
            };
            let pixels = order.iter().flat_map(|&y| rows[y]).copied().collect();
            let f = GifFrame { pixels, interlaced, palette: Some(palette.clone()), ..frame([0, 0, w, h], 0) };
            let image = decode_to_image_bitmap(&gif(w, h, None, &[f])).unwrap();
            let want: Vec<u8> = shown
                .iter()
                .flat_map(|&i| {
                    let [r, g, b] = palette[i as usize];
                    [r, g, b, 255]
                })
                .collect();
            assert!(*image.pixels() == want, "{colors} colors, interlaced {interlaced}");
        }
    }
    // A full table left as it is (a deferred clear).
    let noise: Vec<u8> = (0..20000).map(|_| random()).collect();
    let mut file = b"GIF87a\xC8\x00\x64\x00\xF7\x00\x00".to_vec();
    file.extend((0..=255u8).flat_map(|i| [i, i, i]));
    file.extend(b"\x2C\x00\x00\x00\x00\xC8\x00\x64\x00\x00");
    file.extend(lzw(8, &noise, true));
    let image = decode_to_image_bitmap(&file).unwrap();
    assert!(image.pixels().as_chunks::<4>().0.iter().map(|p| p[0]).eq(noise));
}

#[test]
fn gifs_that_break_the_rules_show_what_browsers_show() {
    // The canvas grown to the first frame; a later one cut to it, one outside it unseen.
    let file = gif(1, 1, None, &[frame([0, 0, 2, 2], 0), frame([1, 1, 5, 5], 1), frame([9, 9, 2, 2], 2)]);
    let want = [drawn(&["rr", "rr"]), drawn(&["rr", "rg"]), drawn(&["rr", "rg"])];
    assert_eq!(all_frames(&animation(&file)), want);
    // A last frame cut short: as far as it goes.
    let noise = GifFrame { pixels: (0..64).map(|i| (i * 7 / 3 % 4) as u8).collect(), ..frame([0, 0, 8, 8], 0) };
    let file = gif(8, 8, None, &[frame([0, 0, 8, 8], 0), noise.clone()]);
    let whole = all_frames(&animation(&file));
    let cut = all_frames(&animation(&file[..file.len() - 12]));
    assert_eq!((cut.len(), &cut[0]), (2, &whole[0]));
    let same = cut[1].iter().zip(&whole[1]).take_while(|(a, b)| a == b).count();
    assert!(same > 8 && cut[1] != whole[1] && cut[1][same..].iter().all(|p| *p == RED), "{same}");
    // A broken frame between: those before it, one alone not repeated.
    let mut file = gif(1, 1, Some(0), &[frame([0, 0, 1, 1], 0), frame([0, 0, 1, 1], 1), frame([0, 0, 1, 1], 2)]);
    let at = file.windows(3).rposition(|w| w == [2, 2, 0x54]).expect("the last frame's data");
    let second = file[..at].windows(2).rposition(|w| w == [2, 2]).expect("the second's");
    file[at] = 13;
    assert_eq!(all_frames(&animation(&file)).len(), 2);
    file[second] = 13;
    let mut frames = animation(&file).frames();
    assert!(frames.next_frame().is_some() && frames.next_frame().is_none() && !frames.restart());
}

#[test]
fn a_webps_frames_are_blended_and_disposed_of() {
    let half = [0, 0, 255, 128];
    let f = |rect, color, blend, dispose| WebPFrame { rect, color, millis: 40, blend, dispose };
    let frames = [
        f([0, 0, 4, 2], RED, false, false),
        f([2, 0, 2, 2], half, true, false),
        f([0, 0, 2, 2], half, false, true),
        f([2, 0, 1, 1], WHITE, true, false),
        f([0, 0, 4, 2], half, true, false),
    ];
    let mix = [127, 0, 128, 255];
    let got = all_frames(&animation(&webp(4, 2, 0, &[], &frames)));
    assert_eq!(got[0], drawn(&["rrrr", "rrrr"]));
    assert_eq!(got[1], [RED, RED, mix, mix, RED, RED, mix, mix]);
    assert_eq!(got[2], [half, half, mix, mix, half, half, mix, mix]);
    assert_eq!(got[3], [CLEAR, CLEAR, WHITE, mix, CLEAR, CLEAR, mix, mix]);
    let over = [63, 0, 192, 255];
    assert_eq!(got[4], [half, half, [127, 127, 255, 255], over, half, half, over, over]);
    assert_eq!(got.len(), 5);
}

#[test]
fn frames_are_the_size_and_the_way_up_of_their_bitmap() {
    // Turned a quarter, and scaled down.
    let exif = chunk(b"EXIF", b"II*\0\x08\0\0\0\x01\0\x12\x01\x03\0\x01\0\0\0\x06\0\0\0\0\0\0\0");
    let f = |rect, color| WebPFrame { rect, color, millis: 40, blend: true, dispose: false };
    let file = webp(8, 4, 0, &exif, &[f([0, 0, 8, 4], RED), f([0, 0, 4, 4], GREEN)]);
    let size = ImageRequestSize::new(2, 4, false).with_allow_animation(true);
    let image = decode_image_oriented(&file, size, ExifOrientationPolicy::RespectPerformant).unwrap();
    assert_eq!((image.width(), image.height()), (2, 4));
    let mut frames = image.animation().unwrap().frames();
    let first = frames.next_frame().unwrap();
    assert_eq!((first.width, first.height, &first.rgba), (2, 4, &*image.pixels()));
    assert_eq!(pixels(&frames.next_frame().unwrap()), drawn(&["gg", "gg", "rr", "rr"]));
}

#[test]
fn one_frame_or_too_many_pixels_arent_animated() {
    let one = gif(1, 1, Some(0), &[frame([0, 0, 1, 1], 0)]);
    assert!(decode_image(&one, animated()).unwrap().animation().is_none());
    let mut big = gif(1, 1, Some(0), &[frame([0, 0, 1, 1], 0), frame([0, 0, 1, 1], 1)]);
    big[6..10].copy_from_slice(&[0x01, 0x10, 0x00, 0x10]); // 4097 x 4096
    let image = decode_image(&big, animated()).unwrap();
    assert!(image.animation().is_none() && image.width() == 2049);
    big[6..10].copy_from_slice(&[0xFF; 4]); // (more than a bitmap holds)
    assert!(decode_image(&big, animated()).is_none());
}

/// Cut anywhere or with any byte changed, a file gives what it gives: no panic, no endless loop.
#[test]
fn broken_files_do_no_harm() {
    let mut frames = vec![frame([0, 0, 6, 6], 0), frame([1, 1, 4, 4], 1), frame([2, 0, 3, 6], 2)];
    frames[1].disposal = 3;
    frames[2].interlaced = true;
    let color = [9, 8, 7, 99];
    let moving = [true, false].map(|b| WebPFrame { rect: [2, 2, 4, 4], color, millis: 1, blend: b, dispose: b });
    for file in [gif(6, 6, Some(3), &frames), webp(6, 6, 0, &[], &moving)] {
        let read = |bytes: &[u8]| {
            if let Some(a) = decode_image(bytes, animated()).and_then(|i| i.animation()) {
                let mut frames = a.frames();
                for _ in 0..2 {
                    while frames.next_frame().is_some() {}
                    frames.restart();
                }
            }
        };
        for n in 0..file.len() {
            read(&file[..n]);
            for value in [0, 1, 0x2C, 0x7F, 0xFF, file[n] ^ 0x10] {
                // (a canvas of hundreds of MB is allowed, and slow)
                let size = if file.starts_with(b"GIF") { 6..10 } else { 24..30 };
                let wide = file.starts_with(b"GIF") && (38..80).contains(&n);
                if !size.contains(&n) && !(wide && value > 0x2C) {
                    let mut changed = file.clone();
                    changed[n] = value;
                    read(&changed);
                }
            }
        }
    }
}

/// A still picture decoded for each power of two that makes it smaller: the whole picture scaled down, to the bit.
fn same_as_scaled_down(file: &[u8], what: &str) {
    let whole = decode_image(file, ImageRequestSize::original()).unwrap_or_else(|| panic!("{what} decodes"));
    let (w, h) = (whole.width(), whole.height());
    let mut sample = 2;
    while sample <= w.max(h) * 2 {
        let size = ImageRequestSize::new((w / sample).max(1), 0, false);
        let s = image_sample_size(w, h, size);
        let side = |n: i32| (n as u32).div_ceil(s as u32) as i32;
        let small = decode_image(file, size).unwrap_or_else(|| panic!("{what} decodes at 1/{s}"));
        let reference = scale_down(&whole, s);
        assert_eq!((small.width(), small.height()), (side(w), side(h)), "{what} 1/{s}");
        assert!(small.pixels() == reference.pixels(), "{what} at 1/{s}: not the whole picture scaled down");
        sample *= 2;
    }
}

#[test]
fn a_gifs_first_frame_decoded_smaller_is_the_whole_one_scaled_down() {
    let mut seed = 11u32;
    let mut random = move || {
        seed = seed.wrapping_mul(1_103_515_245).wrapping_add(12345);
        (seed >> 16) as u8
    };
    // Noise of the four colors, the last see-through.
    let mut noise = |rect: [u16; 4], interlaced: bool| GifFrame {
        pixels: (0..rect[2] as usize * rect[3] as usize).map(|_| random() % 4).collect(),
        transparent: Some(3),
        interlaced,
        ..frame(rect, 0)
    };
    for interlaced in [false, true] {
        // All of the canvas; a part of it (transparent around it); the canvas grown to it; a picture of one row, of
        // one column.
        let cases = [
            ("whole", (37, 23), noise([0, 0, 37, 23], interlaced)),
            ("inside", (41, 29), noise([5, 3, 30, 19], interlaced)),
            ("grown", (4, 4), noise([7, 6, 33, 17], interlaced)),
            ("row", (50, 1), noise([0, 0, 50, 1], interlaced)),
            ("column", (1, 50), noise([0, 0, 1, 50], interlaced)),
        ];
        for (what, (w, h), first) in cases {
            let what = format!("{what}, interlaced {interlaced}");
            let file = gif(w, h, None, std::slice::from_ref(&first));
            same_as_scaled_down(&file, &what);
            // The whole picture is the first frame its animation draws.
            let animated = gif(w, h, None, &[first, frame([0, 0, 1, 1], 1)]);
            let drawn = all_frames(&animation(&animated)).remove(0);
            let whole = decode_image(&file, ImageRequestSize::original()).unwrap();
            assert_eq!(whole.pixels().as_chunks::<4>().0, drawn, "{what}");
        }
        // A frame cut short: drawn as far as it goes, the same smaller.
        let file = gif(40, 40, None, &[noise([2, 2, 36, 36], interlaced)]);
        let cut = &file[..file.len() - 150];
        let clear = |file: &[u8]| {
            let whole = decode_image(file, ImageRequestSize::original()).unwrap();
            whole.pixels().as_chunks::<4>().0.iter().filter(|p| p[3] == 0).count()
        };
        let (all, part) = (clear(&file), clear(cut));
        assert!(part > all + 50, "cut short, interlaced {interlaced}: {part} transparent, {all} uncut");
        same_as_scaled_down(cut, &format!("cut short, interlaced {interlaced}"));
    }
}
