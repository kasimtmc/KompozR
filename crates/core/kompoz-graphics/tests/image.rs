//! Bitmaps, the pixels read from them, content scales, the size an image is decoded at, and image files decoded
//! (the PNG gamma numbers are libpng 1.6.59's, read through its simplified API).

use kompoz_graphics::colorspace::{ColorSpace, ColorSpaces, Illuminant, Rgb, same_space};
use kompoz_graphics::*;
use kompoz_runtime::kompozable_block;
use std::sync::Arc;

// ---- Helpers ------------------------------------------------------------------------------------------------------

fn near(a: f32, b: f32, tolerance: f32) -> bool {
    (a - b).abs() <= tolerance
}

fn data(name: &str) -> Vec<u8> {
    std::fs::read(format!("{}/tests/data/{name}", env!("CARGO_MANIFEST_DIR"))).expect("a test file")
}

/// The pixel at (x, y), RGBA.
fn rgba_at(image: &ImageBitmap, x: i32, y: i32) -> [u8; 4] {
    let p = image.pixels();
    let i = (y * image.width() + x) as usize * 4;
    [p[i], p[i + 1], p[i + 2], p[i + 3]]
}

fn argb_at(b: &ImageBitmap, x: i32, y: i32) -> u32 {
    let mut c = [0u32];
    kompozable_block!({
        b.read_pixels(&mut c, start_x = x, start_y = y, width = 1, height = 1);
    });
    c[0]
}

/// Its RGB within `tolerance` of `rgb`, and opaque.
fn near_rgb(p: [u8; 4], rgb: u32, tolerance: i32) -> bool {
    let want = [(rgb >> 16) as u8, (rgb >> 8) as u8, rgb as u8];
    (0..3).all(|c| (p[c] as i32 - want[c] as i32).abs() <= tolerance) && p[3] == 255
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

/// A PNG of its parts: its header's fields, the chunks before its data (gAMA, sRGB, sBIT, PLTE, tRNS, acTL,
/// fcTL…), its data as written (each row's filter byte first; an interlaced one's passes one after another), and
/// any chunks after it.
#[allow(clippy::too_many_arguments)]
fn png_file(
    w: u32,
    h: u32,
    depth: u8,
    color: u8,
    interlaced: bool,
    before: &[(&[u8; 4], Vec<u8>)],
    raw: &[u8],
    after: &[(&[u8; 4], Vec<u8>)],
) -> Vec<u8> {
    let mut out = b"\x89PNG\r\n\x1a\n".to_vec();
    let mut chunk = |kind: &[u8; 4], body: &[u8]| {
        out.extend_from_slice(&(body.len() as u32).to_be_bytes());
        let mut typed = kind.to_vec();
        typed.extend_from_slice(body);
        out.extend_from_slice(&typed);
        out.extend_from_slice(&crc32(&typed).to_be_bytes());
    };
    let mut ihdr = Vec::new();
    ihdr.extend_from_slice(&w.to_be_bytes());
    ihdr.extend_from_slice(&h.to_be_bytes());
    ihdr.extend_from_slice(&[depth, color, 0, 0, interlaced as u8]);
    chunk(b"IHDR", &ihdr);
    for (kind, body) in before {
        chunk(kind, body);
    }
    chunk(b"IDAT", &zlib_stored(raw));
    for (kind, body) in after {
        chunk(kind, body);
    }
    chunk(b"IEND", &[]);
    out
}

/// Rows with no filter, each its samples as given.
fn rows(rows: &[Vec<u8>]) -> Vec<u8> {
    rows.iter().flat_map(|r| std::iter::once(0).chain(r.iter().copied())).collect()
}

fn gama(g: u32) -> (&'static [u8; 4], Vec<u8>) {
    (b"gAMA", g.to_be_bytes().to_vec())
}

/// Values big-endian.
fn be16(values: &[u16]) -> Vec<u8> {
    values.iter().flat_map(|v| v.to_be_bytes()).collect()
}

fn png_rgba(bytes: &[u8]) -> Vec<[u8; 4]> {
    decode_png(bytes).expect("a PNG").rgba.as_chunks::<4>().0.to_vec()
}

/// A BMP of its parts: a 40-byte header, what follows it (masks, palette) and the rows as they are in the file
/// (padded to 4 bytes; the bottom one first when the height is positive).
fn bmp(w: i32, h: i32, bpp: u16, compression: u32, extra: &[u8], rows: &[u8], colors: u32) -> Vec<u8> {
    let mut out = b"BM".to_vec();
    let offset = 14 + 40 + extra.len() as u32;
    for v in [offset + rows.len() as u32, 0, offset, 40, w as u32, h as u32] {
        out.extend_from_slice(&v.to_le_bytes());
    }
    out.extend_from_slice(&1u16.to_le_bytes());
    out.extend_from_slice(&bpp.to_le_bytes());
    for v in [compression, rows.len() as u32, 2835, 2835, colors, 0] {
        out.extend_from_slice(&v.to_le_bytes());
    }
    out.extend_from_slice(extra);
    out.extend_from_slice(rows);
    out
}

// ---- Bitmaps ------------------------------------------------------------------------------------------------------

#[test]
fn bitmaps_are_composes() {
    let srgb: &Rgb = &ColorSpaces::Srgb;
    let clear = ImageBitmap::new(4, 3, ImageBitmapConfig::Argb8888, true, srgb);
    assert!(clear.config() == ImageBitmapConfig::Argb8888 && clear.has_alpha());
    assert!(argb_at(&clear, 1, 1) == 0 && clear.version() == 1);
    // Compose's defaults: Argb8888, with alpha, in sRGB.
    let by_default = kompozable_block!({ ImageBitmap(4, 3) });
    assert!(by_default.config() == ImageBitmapConfig::Argb8888 && by_default.has_alpha());
    assert!(same_space(by_default.color_space(), &ColorSpaces::Srgb) && by_default.width() == 4);
    let rgb565 = kompozable_block!({ ImageBitmap(4, 3, config = ImageBitmapConfig::Rgb565) });
    assert_eq!(argb_at(&rgb565, 2, 2), 0xFF000000);
    assert!(!ImageBitmap::new(4, 3, ImageBitmapConfig::Rgb565, true, srgb).has_alpha());
    assert_eq!(argb_at(&ImageBitmap::new(4, 3, ImageBitmapConfig::Argb8888, false, srgb), 0, 0), 0xFF000000);
    let alpha8 = ImageBitmap::new(4, 3, ImageBitmapConfig::Alpha8, false, srgb);
    assert!(argb_at(&alpha8, 0, 0) == 0 && alpha8.has_alpha());
    let f16 = ImageBitmap::new(2, 1, ImageBitmapConfig::F16, false, srgb);
    assert_eq!(*f16.floats(), vec![0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0]);
    assert!(ImageBitmap::try_new(0, 3, ImageBitmapConfig::Argb8888, true, srgb).is_none());
    // Bigger than a texture (Android's Bitmap.createBitmap: a renderer draws into it in tiles), up to what a bitmap
    // holds. (Its pixels zeroed by the allocator, not touched: no memory taken until they are written.)
    let big = ImageBitmap::new(8192, 7000, ImageBitmapConfig::Argb8888, true, srgb);
    assert!(big.is_blank() && big.pixels().len() == 8192 * 7000 * 4);
    assert!(ImageBitmap::try_new(MAX_BITMAP_DIMENSION + 1, 3, ImageBitmapConfig::Argb8888, true, srgb).is_none());
    assert!(ImageBitmap::try_new(20000, 20000, ImageBitmapConfig::Argb8888, true, srgb).is_none()); // (past 2^28)
    assert!(ImageBitmap::size_ok(MAX_BITMAP_DIMENSION, 8192) && !ImageBitmap::size_ok(MAX_BITMAP_DIMENSION, 8193));
    let zero = std::panic::AssertUnwindSafe(|| ImageBitmap::new(0, 3, ImageBitmapConfig::Argb8888, true, srgb));
    assert!(std::panic::catch_unwind(zero).is_err());
    // Its color space: a built-in one as it is, another kept.
    let p3 = ImageBitmap::new(1, 1, ImageBitmapConfig::Argb8888, true, &ColorSpaces::DisplayP3);
    assert!(same_space(p3.color_space(), &ColorSpaces::DisplayP3));
    let extended = ImageBitmap::new(4, 4, ImageBitmapConfig::F16, true, &ColorSpaces::LinearExtendedSrgb);
    assert!(same_space(extended.color_space(), &ColorSpaces::LinearExtendedSrgb));
    let own = ColorSpaces::DisplayP3.adapt(Illuminant::D50);
    let own = own.as_rgb().expect("an Rgb");
    let adapted = ImageBitmap::new(1, 1, ImageBitmapConfig::Argb8888, true, own);
    assert!(adapted.color_space().equals(own) && !same_space(adapted.color_space(), own));
    // Copies are the same bitmap; another is another.
    assert!(clear.clone() == clear && clear != ImageBitmap::new(4, 3, ImageBitmapConfig::Argb8888, true, srgb));
    assert!(clear.id() != by_default.id());
    clear.prepare_to_draw();

    let two =
        ImageBitmap::from_pixels(2, 2, vec![255, 0, 0, 255, 0, 255, 0, 128, 0, 0, 255, 255, 10, 20, 30, 0]).unwrap();
    assert!(ImageBitmap::from_pixels(2, 2, vec![0; 15]).is_none() && ImageBitmap::from_pixels(0, 2, vec![]).is_none());
    // From the second, rows three apart.
    let mut all = vec![7u32; 9];
    kompozable_block!({
        two.read_pixels(&mut all, 0, 0, 2, 2, buffer_offset = 1, stride = Some(3));
    });
    assert_eq!(all[..6], [7, 0xFFFF0000, 0x8000FF00, 7, 0xFF0000FF, 0x000A141E]);
    // Past its edge: nothing there ((2, 1) left as it was).
    kompozable_block!({
        two.read_pixels(&mut all, start_x = 1, start_y = 1, width = 2, height = 2);
    });
    assert!(all[0] == 0x000A141E && all[1] == 0xFFFF0000);
    // Past the buffer's end: nothing either.
    let mut short = [0u32; 3];
    two.read_pixels(&mut short);
    assert_eq!(short, [0xFFFF0000, 0x8000FF00, 0xFF0000FF]);
    let map = two.to_pixel_map();
    assert!(map.width == 2 && map.height == 2 && map.stride == 2);
    assert_eq!(map.get(1, 0), Color::from_argb(0x8000FF00));
    assert_eq!(map.get(0, 1), Color::hex(0x0000FF));
    let part = kompozable_block!({ two.to_pixel_map(start_x = 1, width = 1) });
    assert!(part.width == 1 && part.get(0, 1) == Color::from_argb(0x000A141E));

    // What each config keeps of what is drawn (premultiplied, as a renderer gives it).
    let stored = |config: ImageBitmapConfig, has_alpha: bool, premultiplied: [u8; 4]| {
        let b = ImageBitmap::new(1, 1, config, has_alpha, srgb);
        b.store(&premultiplied, true);
        (argb_at(&b, 0, 0), b.version())
    };
    // (Straight: 127.5 and 63.75.)
    assert_eq!(stored(ImageBitmapConfig::Argb8888, true, [100, 50, 0, 200]), (0xC8804000, 2));
    assert_eq!(stored(ImageBitmapConfig::Gpu, true, [100, 50, 0, 200]).0, 0xC8804000);
    // (Over black.)
    assert_eq!(stored(ImageBitmapConfig::Argb8888, false, [100, 50, 0, 200]).0, 0xFF643200);
    assert_eq!(stored(ImageBitmapConfig::Alpha8, true, [100, 50, 0, 200]).0, 0xC8000000);
    // 12/31, 12/63, 0; rounded (as Skia stores them): 16/31, 17/63, 4/31.
    assert_eq!(stored(ImageBitmapConfig::Rgb565, true, [100, 50, 0, 200]).0, 0xFF633100);
    assert_eq!(stored(ImageBitmapConfig::Rgb565, true, [128, 70, 30, 255]).0, 0xFF844521);
    let fine = ImageBitmap::new(1, 1, ImageBitmapConfig::F16, true, srgb);
    // (Past 1 too.)
    fine.store_floats(&[0.5004 * 0.5, 2.0 * 0.5, 0.0, 0.5], true);
    let f = fine.floats();
    assert!(f.len() == 4 && near(f[0], 1025.0 / 2048.0, 1e-7) && near(f[1], 2.0, 1e-6) && near(f[3], 0.5, 1e-7));
    assert_eq!(argb_at(&fine, 0, 0), 0x8080FF00);
    // Too few pixels: nothing kept. Kept without a draw: the same version.
    let b = ImageBitmap::new(2, 1, ImageBitmapConfig::Argb8888, true, srgb);
    b.store(&[255; 7], true);
    assert!(b.version() == 1 && argb_at(&b, 0, 0) == 0);
    b.store(&[255; 8], false);
    assert!(b.version() == 1 && argb_at(&b, 1, 0) == 0xFFFFFFFF && b.pixels_current());
    // Drawn into where only a renderer has its pixels: a new version, the CPU copy behind it.
    b.drawn_on_renderer();
    assert!(b.version() == 2 && !b.pixels_current());
}

#[test]
fn an_argb8888_bitmap_keeps_8_bit_pixels_as_the_general_path_does() {
    // Every channel value under every alpha (a 256 x 256 picture: x the channel, y the alpha), stored through the
    // 8-bit path (store, store_version, kept_argb8888 + replace_pixels) and through the general one (a pixel
    // writer's parts): the same pixels kept, with alpha and without.
    let srgb = &ColorSpaces::Srgb;
    let mut premultiplied = Vec::with_capacity(256 * 256 * 4);
    for a in 0..256u32 {
        for c in 0..256u32 {
            let p = c.min(a) as u8; // (premultiplied: never past the alpha)
            let q = (c * 7 % 256).min(a) as u8;
            premultiplied.extend_from_slice(&[p, q, (255 - c).min(a) as u8, a as u8]);
        }
    }
    for has_alpha in [true, false] {
        let general = ImageBitmap::new(256, 256, ImageBitmapConfig::Argb8888, has_alpha, srgb);
        let mut writer = general.pixel_writer();
        for band in 0..4 {
            writer.put(0, band * 64, 256, 64, &premultiplied[band as usize * 64 * 256 * 4..]);
        }
        writer.finish(true);
        let stored = ImageBitmap::new(256, 256, ImageBitmapConfig::Argb8888, has_alpha, srgb);
        stored.store(&premultiplied, true);
        let at_version = ImageBitmap::new(256, 256, ImageBitmapConfig::Argb8888, has_alpha, srgb);
        let version = at_version.drawn_on_renderer();
        at_version.store_version(&premultiplied, version);
        let replaced = ImageBitmap::new(256, 256, ImageBitmapConfig::Argb8888, has_alpha, srgb);
        assert!(replaced.replace_pixels(ImageBitmap::kept_argb8888(&premultiplied, has_alpha)));
        let expected = general.cpu_copy().1;
        for b in [&stored, &at_version, &replaced] {
            assert!(b.cpu_copy().1 == expected, "has_alpha {has_alpha}");
            assert!(b.pixels_current());
        }
    }
}

#[test]
fn a_plug_ins_content_is_the_renderers_until_replaced() {
    use std::sync::Arc;
    let srgb: &Rgb = &ColorSpaces::Srgb;
    let content = || -> Arc<dyn std::any::Any + Send + Sync> { Arc::new(7u32) };
    let b = ImageBitmap::new(2, 1, ImageBitmapConfig::Argb8888, true, srgb);
    assert!(b.content().is_none());
    // Content a renderer's plug-in draws on the GPU: a new version only the renderer has.
    let c = content();
    assert!(b.show_content(c.clone()));
    assert!(b.version() == 2 && !b.pixels_current() && b.content().is_some_and(|v| Arc::ptr_eq(&v, &c)));
    // Read back (a store that isn't a draw): still that content.
    b.store(&[255; 8], false);
    assert!(b.pixels_current() && b.content().is_some());
    // Pixels of its own, or drawn into: no longer the plug-in's.
    assert!(b.replace_pixels(vec![0; 8]));
    assert!(b.content().is_none());
    assert!(b.show_content(content()));
    b.drawn_on_renderer();
    assert!(b.content().is_none());
    // Only an Argb8888 one.
    let mask = ImageBitmap::new(2, 1, ImageBitmapConfig::Alpha8, true, srgb);
    assert!(!mask.show_content(content()) && mask.content().is_none());
}

// ---- Sizes and scales ---------------------------------------------------------------------------------------------

#[test]
fn a_bitmap_held_weakly_lives_only_while_held() {
    let srgb: &Rgb = &ColorSpaces::Srgb;
    let bitmap = ImageBitmap::new(2, 2, ImageBitmapConfig::Argb8888, true, srgb);
    let other = ImageBitmap::new(2, 2, ImageBitmapConfig::Argb8888, true, srgb);
    let weak = bitmap.downgrade();
    assert!(weak.is_alive() && weak.is_of(&bitmap) && !weak.is_of(&other));
    assert_eq!(weak.upgrade(), Some(bitmap.clone()));
    assert!(weak == bitmap.clone().downgrade() && weak != other.downgrade());
    drop(bitmap);
    assert!(!weak.is_alive() && weak.upgrade().is_none());
    assert_eq!(format!("{weak:?}"), "WeakImageBitmap(gone)");
}

#[test]
fn images_are_decoded_smaller_by_powers_of_two_never_below_the_size() {
    let size = ImageRequestSize::new;
    // Fitted: 1000 x 750. Cropped: 2000 x 1500 covers it.
    assert_eq!(image_sample_size(4000, 3000, size(1000, 1000, false)), 4);
    assert_eq!(image_sample_size(4000, 3000, size(1000, 1000, true)), 2);
    assert!(
        image_sample_size(4000, 3000, size(500, 0, false)) == 8
            && image_sample_size(4000, 3000, size(0, 1500, false)) == 2
    );
    // 1000 would be too narrow.
    assert_eq!(image_sample_size(4000, 3000, size(1001, 0, false)), 2);
    assert!(image_sample_size(300, 200, size(1000, 1000, false)) == 1);
    assert!(image_sample_size(4000, 3000, ImageRequestSize::default()) == 1);
    // At most MAX_IMAGE_DIMENSION across by default: 2500; at its full size with no cap (Coil's
    // maxBitmapSize(Size.ORIGINAL)), or within another; and never past what a bitmap holds.
    assert_eq!(image_sample_size(10000, 100, ImageRequestSize::default()), 4);
    assert_eq!(image_sample_size(10000, 100, ImageRequestSize::original()), 1);
    assert_eq!(image_sample_size(10000, 100, ImageRequestSize::default().with_max_size(0, 50)), 2);
    assert_eq!(image_sample_size(10000, 9000, ImageRequestSize::original().with_max_size(8192, 0)), 2);
    assert_eq!(image_sample_size(30000, 20000, ImageRequestSize::original()), 2); // (600 MP: past 2^28)
    assert_eq!(image_sample_size(40000, 100, ImageRequestSize::original()), 2); // (past 32768 across)
    assert!(ImageRequestSize::original().any() && ImageRequestSize::default().max_width == MAX_IMAGE_DIMENSION);
    assert!(image_covers(1000, 750, size(1000, 1000, false)) && !image_covers(1000, 750, size(1000, 1000, true)));
    assert!(image_covers(2000, 1500, size(1000, 1000, true)) && !image_covers(5, 5, ImageRequestSize::default()));
    assert!(!image_covers(999, 750, size(1000, 0, false)) && ImageRequestSize::default().any());
    // Scaled down by averaging, weighted by alpha (a transparent pixel adds no color).
    let image = ImageBitmap::from_pixels(
        3,
        2,
        vec![255, 0, 0, 255, 0, 0, 255, 255, 0, 255, 0, 255, 255, 0, 0, 255, 255, 255, 255, 0, 255, 0, 255, 0],
    )
    .unwrap();
    let half = scale_down(&image, 2);
    assert!(half.width() == 2 && half.height() == 1);
    assert_eq!(*half.pixels(), vec![170, 0, 85, 191, 0, 255, 0, 128]);
    assert!(scale_down(&image, 1) == image);
}

#[test]
fn content_scales_are_composes() {
    let (photo, box_) = (Size::new(200.0, 100.0), Size::new(100.0, 100.0));
    let scale = |s: ContentScale| s.compute_scale_factor(photo, box_);
    // 2:1 into a square: fitted, letterboxed (100 x 50); cropped, filling it and showing the middle half.
    assert_eq!(scale(ContentScale::Fit), ScaleFactor::new(0.5, 0.5));
    assert_eq!(photo * scale(ContentScale::Fit), Size::new(100.0, 50.0));
    assert_eq!(scale(ContentScale::Crop), ScaleFactor::new(1.0, 1.0));
    assert_eq!(scale(ContentScale::FillBounds), ScaleFactor::new(0.5, 1.0));
    assert_eq!(scale(ContentScale::FillWidth), ScaleFactor::new(0.5, 0.5));
    assert_eq!(scale(ContentScale::FillHeight), ScaleFactor::new(1.0, 1.0));
    // Inside: as it is unless too big.
    assert_eq!(scale(ContentScale::Inside), ScaleFactor::new(0.5, 0.5));
    assert_eq!(ContentScale::Inside.compute_scale_factor(Size::new(50.0, 20.0), box_), ScaleFactor::new(1.0, 1.0));
    assert!(
        ContentScale::None == ContentScale::FixedScale(1.0) && scale(ContentScale::None) == ScaleFactor::new(1.0, 1.0)
    );
    assert_eq!(scale(ContentScale::FixedScale(3.0)), ScaleFactor::new(3.0, 3.0));
    // One's own: equal only to itself.
    struct Thirds;
    impl ComputeScaleFactor for Thirds {
        fn compute_scale_factor(&self, src_size: Size, dst_size: Size) -> ScaleFactor {
            ScaleFactor::new(dst_size.width / src_size.width / 3.0, 1.0 / 3.0)
        }
    }
    let thirds = ContentScale::Custom(Arc::new(Thirds));
    assert_eq!(scale(thirds.clone()), ScaleFactor::new(0.5 / 3.0, 1.0 / 3.0));
    assert!(
        thirds == thirds.clone() && thirds != ContentScale::Custom(Arc::new(Thirds)) && thirds != ContentScale::Fit
    );
    // ScaleFactor's arithmetic.
    let f = ScaleFactor::new(2.0, 4.0);
    assert!(f * 0.5 == ScaleFactor::new(1.0, 2.0) && f / 2.0 == ScaleFactor::new(1.0, 2.0));
    assert!(f * Size::new(3.0, 3.0) == Size::new(6.0, 12.0) && Size::new(4.0, 4.0) / f == Size::new(2.0, 1.0));
    assert_eq!(lerp_scale_factor(f, ScaleFactor::new(4.0, 0.0), 0.5), ScaleFactor::new(3.0, 2.0));
    assert!(ScaleFactor::Unspecified.is_unspecified() && f.is_specified());
    assert_eq!(ScaleFactor::Unspecified.take_or_else(|| f), f);
    assert_eq!(f.copy(None, Some(1.0)), ScaleFactor::new(2.0, 1.0));
    assert_eq!(format!("{f:?}"), "ScaleFactor(2.0, 4.0)");
}

// ---- Decoding -----------------------------------------------------------------------------------------------------

/// 64x32 pictures, the left half #D32F2F and the right half #1976D2 (written by libjpeg-turbo at
/// quality 95 without chroma subsampling, and by libwebp, lossless): decoded as they are, and scaled down.
#[test]
fn images_are_decoded() {
    let check = |bytes: &[u8], size: ImageRequestSize, w: i32, h: i32, tolerance: i32| {
        let image = decode_image(bytes, size).expect("decoded");
        assert_eq!((image.width(), image.height()), (w, h));
        assert!(near_rgb(rgba_at(&image, w / 4, h / 2), 0xD32F2F, tolerance), "{:?}", rgba_at(&image, w / 4, h / 2));
        assert!(near_rgb(rgba_at(&image, w * 3 / 4, h / 2), 0x1976D2, tolerance));
    };
    let (jpeg, webp) = (data("halves.jpg"), data("halves.webp"));
    check(&jpeg, ImageRequestSize::default(), 64, 32, 6);
    check(&jpeg, ImageRequestSize::new(32, 16, false), 32, 16, 6);
    check(&jpeg, ImageRequestSize::new(8, 4, false), 8, 4, 6);
    check(&webp, ImageRequestSize::default(), 64, 32, 0);
    check(&webp, ImageRequestSize::new(16, 8, false), 16, 8, 1);
    // Not a picture after all.
    assert!(decode_image(&[0xFF, 0xD8, 0xFF, 0, 1, 2, 3, 4, 5, 6, 7, 8], ImageRequestSize::default()).is_none());
    assert!(
        decode_to_image_bitmap(&jpeg).is_some_and(|b| b.width() == 64 && b.config() == ImageBitmapConfig::Argb8888)
    );
}

/// PNG written and read back as it was; BMP read in each of its kinds; what isn't either, or is cut short, not
/// read.
#[test]
fn png_and_bmp_are_read() {
    // 3 x 2.
    let rgba = vec![255, 0, 0, 255, 0, 255, 0, 128, 0, 0, 255, 0, 10, 20, 30, 40, 200, 100, 50, 255, 1, 2, 3, 4];
    let png = encode_png(3, 2, &rgba).unwrap();
    let back = decode_png(&png).unwrap();
    assert!(back.width == 3 && back.height == 2 && back.rgba == rgba);
    // (Through the image loader too.)
    let image = decode_image(&png, ImageRequestSize::default()).unwrap();
    assert!(image.width() == 3 && image.height() == 2 && *image.pixels() == rgba);
    let path = std::path::Path::new(env!("CARGO_TARGET_TMPDIR")).join("kompoz-graphics-image-test.png");
    save_png(&path, 3, 2, &rgba).unwrap();
    assert_eq!(std::fs::read(&path).unwrap(), png);
    std::fs::remove_file(&path).unwrap();
    assert!(encode_png(0, 2, &rgba).is_none() && encode_png(3, 3, &rgba).is_none());
    // 16 bits saying nothing of their gamma: sRGB, as written (libpng alone would take them as linear).
    let deep = png_file(2, 1, 16, 2, false, &[], &rows(&[be16(&[0x8080, 0x4040, 0xFFFF, 0, 0x1010, 0xC0C0])]), &[]);
    assert_eq!(decode_png(&deep).unwrap().rgba, vec![0x80, 0x40, 0xFF, 255, 0, 0x10, 0xC0, 255]);

    let read = |bytes: &[u8]| decode_image(bytes, ImageRequestSize::default()).map(|b| b.pixels().to_vec());
    // 24 bits, the bottom row first, each row padded to 4 bytes.
    let b24 = decode_bmp(&bmp(2, 2, 24, 0, &[], &[3, 2, 1, 6, 5, 4, 0, 0, 30, 20, 10, 60, 50, 40, 0, 0], 0)).unwrap();
    assert!(b24.width == 2 && b24.height == 2);
    assert_eq!(b24.rgba, vec![10, 20, 30, 255, 40, 50, 60, 255, 1, 2, 3, 255, 4, 5, 6, 255]);
    // 32 bits, the top row first (a negative height): the fourth byte is alpha, unless it is 0 everywhere.
    assert_eq!(read(&bmp(2, -1, 32, 0, &[], &[3, 2, 1, 128, 6, 5, 4, 0], 0)), Some(vec![1, 2, 3, 128, 4, 5, 6, 0]));
    assert_eq!(read(&bmp(2, -1, 32, 0, &[], &[3, 2, 1, 0, 6, 5, 4, 0], 0)), Some(vec![1, 2, 3, 255, 4, 5, 6, 255]));
    // A palette: 8, 4 and 1 bits an index (red, green, blue: BGRx).
    let palette = [0, 0, 255, 0, 0, 255, 0, 0, 255, 0, 0, 0];
    let want = vec![255, 0, 0, 255, 0, 255, 0, 255, 0, 0, 255, 255];
    assert_eq!(read(&bmp(3, 1, 8, 0, &palette, &[0, 1, 2, 0], 3)), Some(want.clone()));
    assert_eq!(read(&bmp(3, 1, 4, 0, &palette, &[0x01, 0x20, 0, 0], 3)), Some(want));
    assert_eq!(read(&bmp(2, 1, 1, 0, &palette[..8], &[0x40, 0, 0, 0], 2)), Some(vec![255, 0, 0, 255, 0, 255, 0, 255]));
    // 16 bits by bit fields (5-6-5), and by default 5-5-5.
    let masks565 = [0x00, 0xF8, 0, 0, 0xE0, 0x07, 0, 0, 0x1F, 0, 0, 0];
    assert_eq!(
        read(&bmp(2, 1, 16, 3, &masks565, &[0x00, 0xF8, 0x1F, 0x00], 0)),
        Some(vec![255, 0, 0, 255, 0, 0, 255, 255])
    );
    assert_eq!(read(&bmp(1, 1, 16, 0, &[], &[0xE0, 0x03, 0, 0], 0)), Some(vec![0, 255, 0, 255]));
    // Not read: run-length encoded, cut short, neither.
    assert_eq!(read(&bmp(2, 1, 8, 1, &palette, &[0, 1, 2, 0], 3)), None);
    let mut cut = bmp(2, 2, 24, 0, &[], &[7; 16], 0);
    cut.pop();
    assert_eq!(read(&cut), None);
    assert_eq!(read(&png[..png.len() / 2]), None);
    assert_eq!(read(b"GIF89a\0\0\0\0\0\0"), None);
}

/// A BMP decoded smaller, for each power of two that makes it smaller, of each kind (palettes of 1, 4 and 8 bits, 16
/// bits by default and by bit fields, 24, 32 with alpha and with a fourth byte 0 everywhere; the bottom row first
/// and the top), is the whole picture scaled down, to the bit: its rows are scaled down as they are read.
#[test]
fn a_bmp_decoded_smaller_is_the_whole_one_scaled_down() {
    let mut seed = 5u32;
    let mut random = move || {
        seed = seed.wrapping_mul(1_103_515_245).wrapping_add(12345);
        (seed >> 16) as u8
    };
    let palette: Vec<u8> = (0..256 * 4).map(|_| random()).collect();
    let masks565 = [0x00, 0xF8, 0, 0, 0xE0, 0x07, 0, 0, 0x1F, 0, 0, 0];
    for (w, h) in [(37, 23), (1, 50), (50, 1), (64, 64), (129, 66)] {
        for (bpp, compression, extra, colors) in [
            (1u16, 0, &palette[..8], 2),
            (4, 0, &palette[..64], 16),
            (8, 0, &palette[..], 256),
            (16, 0, &[][..], 0),
            (16, 3, &masks565[..], 0),
            (24, 0, &[][..], 0),
            (32, 0, &[][..], 0),
        ] {
            let stride = (w as usize * bpp as usize).div_ceil(32) * 4;
            let mut rows: Vec<u8> = (0..stride * h as usize).map(|_| random()).collect();
            let mut kinds = vec![("", rows.clone())];
            if bpp == 32 {
                // (A fourth byte of 0 everywhere: opaque.)
                rows.iter_mut().skip(3).step_by(4).for_each(|a| *a = 0);
                kinds.push((" alpha 0", rows));
            }
            for (kind, rows) in kinds {
                for top_down in [false, true] {
                    let file = bmp(w, if top_down { -h } else { h }, bpp, compression, extra, &rows, colors);
                    let what = format!("{w}x{h} {bpp} bits{kind}, top down {top_down}");
                    let whole = decode_image(&file, ImageRequestSize::original()).expect(&what);
                    assert!(whole.pixels()[..] == decode_bmp(&file).expect(&what).rgba[..], "{what}");
                    let mut sample = 2;
                    while sample <= w.max(h) * 2 {
                        let size = ImageRequestSize::new((w / sample).max(1), 0, false);
                        let s = image_sample_size(w, h, size);
                        let side = |n: i32| (n as u32).div_ceil(s as u32) as i32;
                        let small = decode_image(&file, size).expect(&what);
                        assert_eq!((small.width(), small.height()), (side(w), side(h)), "{what} 1/{s}");
                        assert!(small.pixels() == scale_down(&whole, s).pixels(), "{what} at 1/{s}");
                        sample *= 2;
                    }
                }
            }
        }
    }
}

/// A PNG's gamma corrected to sRGB's as libpng's simplified API corrects it (its gAMA chunk; an sRGB chunk over
/// it; none: sRGB), byte for byte as libpng 1.6.59: 8 bits by its 8-bit table, 16 by its 16-to-8 table (11 bits
/// of the input, or the significant bits sBIT says, at most 8 dropped), alpha left as it is.
#[test]
fn png_gamma_is_corrected_as_libpngs() {
    let ramp8 = rows(&[(0..=255).collect()]);
    let at = |pixels: &[[u8; 4]], i: &[usize]| i.iter().map(|&i| pixels[i]).collect::<Vec<_>>();
    let gray = |v: u8, a: u8| [v, v, v, a];
    // Linear (gAMA 1.0) and 2.2 data, made sRGB's.
    let linear = png_rgba(&png_file(256, 1, 8, 0, false, &[gama(100_000)], &ramp8, &[]));
    assert_eq!(
        at(&linear, &[0, 1, 10, 64, 128, 200, 254, 255]),
        [0, 21, 59, 136, 186, 228, 255, 255].map(|v| gray(v, 255))
    );
    let dark = png_rgba(&png_file(256, 1, 8, 0, false, &[gama(220_000)], &ramp8, &[]));
    assert_eq!(at(&dark, &[1, 10, 64, 128, 200]), [81, 131, 192, 221, 243].map(|v| gray(v, 255)));
    // sRGB's own (within 5% of it), an sRGB chunk over a gAMA one, or none: as they are.
    for before in [vec![gama(45_455)], vec![gama(47_000)], vec![gama(100_000), (b"sRGB", vec![0])], vec![]] {
        let same = png_rgba(&png_file(256, 1, 8, 0, false, &before, &ramp8, &[]));
        assert!(same.iter().enumerate().all(|(i, p)| *p == gray(i as u8, 255)));
    }
    // A palette's colors corrected, its alpha not; a 4-bit gray's scaled to 8 bits first; an RGBA's alpha not.
    let palette: Vec<u8> = (0..=255u8).flat_map(|i| [i, 255 - i, i / 3]).collect();
    let indexed = png_rgba(&png_file(
        256,
        1,
        8,
        3,
        false,
        &[gama(100_000), (b"PLTE", palette), (b"tRNS", (0..=255).collect())],
        &ramp8,
        &[],
    ));
    assert_eq!(
        at(&indexed, &[0, 10, 128, 254]),
        [[0, 255, 0, 0], [59, 250, 34, 10], [186, 186, 112, 128], [255, 21, 154, 254]]
    );
    let nibbles: Vec<u8> = (0..8u8).map(|i| (2 * i) << 4 | (2 * i + 1)).collect();
    let gray4 = png_rgba(&png_file(16, 1, 4, 0, false, &[gama(100_000)], &rows(&[nibbles]), &[]));
    assert_eq!(at(&gray4, &[0, 1, 10]), [gray(0, 255), gray(74, 255), gray(212, 255)]);
    let rgba8: Vec<u8> = (0..=255u8).flat_map(|v| [v, 255 - v, v / 2, v]).collect();
    let rgba8 = png_rgba(&png_file(256, 1, 8, 6, false, &[gama(100_000)], &rows(&[rgba8]), &[]));
    assert_eq!(
        at(&rgba8, &[0, 10, 128, 254]),
        [[0, 255, 0, 0], [59, 250, 43, 10], [186, 186, 136, 128], [255, 21, 186, 254]]
    );

    // 16 bits: every 7th value.
    let values: Vec<u16> = (0..=65535u32).step_by(7).map(|v| v as u16).chain([65535]).collect();
    let ramp16 = rows(&[be16(&values)]);
    let picks = [0, 1, 100, 938, 4681, 9000, 9362];
    let deep = |before: &[(&[u8; 4], Vec<u8>)]| {
        png_rgba(&png_file(values.len() as u32, 1, 16, 0, false, before, &ramp16, &[]))
    };
    assert_eq!(at(&deep(&[gama(100_000)]), &picks), [0, 0, 31, 89, 186, 250, 255].map(|v| gray(v, 255)));
    assert_eq!(at(&deep(&[]), &picks), [0, 0, 3, 26, 127, 245, 255].map(|v| gray(v, 255)));
    // 10 significant bits: 6 dropped.
    assert_eq!(
        at(&deep(&[gama(100_000), (b"sBIT", vec![10])]), &picks),
        [0, 0, 30, 89, 186, 250, 255].map(|v| gray(v, 255))
    );
    // A gray's tRNS: that value transparent.
    let keyed = deep(&[gama(100_000), (b"tRNS", 700u16.to_be_bytes().to_vec())]);
    assert_eq!(at(&keyed, &[99, 100, 101]), [gray(31, 255), gray(31, 0), gray(32, 255)]);
    let rgba16: Vec<u16> = values.iter().flat_map(|&v| [v, 65535 - v, v / 2, v]).collect();
    let rgba16 = |before: &[(&[u8; 4], Vec<u8>)]| {
        png_rgba(&png_file(values.len() as u32, 1, 16, 6, false, before, &rows(&[be16(&rgba16)]), &[]))
    };
    assert_eq!(
        at(&rgba16(&[]), &picks),
        [
            [0, 255, 0, 0],
            [0, 255, 0, 0],
            [3, 252, 1, 3],
            [26, 229, 13, 26],
            [127, 128, 64, 127],
            [245, 10, 123, 245],
            [255, 0, 127, 255]
        ]
    );
    assert_eq!(
        at(&rgba16(&[gama(100_000)]), &picks),
        [
            [0, 255, 0, 0],
            [0, 255, 0, 0],
            [31, 254, 22, 3],
            [89, 243, 65, 26],
            [186, 186, 136, 127],
            [250, 58, 183, 245],
            [255, 0, 186, 255]
        ]
    );
}

/// PNGs of every kind: gray of 1, 2, 4, 8 and 16 bits, with alpha or a tRNS color, RGB, palettes, Adam7-interlaced;
/// an animated one's default image (its first frame, or an image apart from its frames, as libpng reads it).
#[test]
fn pngs_of_every_kind_are_read() {
    let gray = |v: u8| [v, v, v, 255];
    // Gray, 1 and 2 bits: scaled to 8.
    assert_eq!(
        png_rgba(&png_file(8, 1, 1, 0, false, &[], &rows(&[vec![0b1010_0000]]), &[]))[..3],
        [gray(255), gray(0), gray(255)]
    );
    assert_eq!(
        png_rgba(&png_file(4, 1, 2, 0, false, &[], &rows(&[vec![0b00_01_10_11]]), &[])),
        [gray(0), gray(85), gray(170), gray(255)]
    );
    // Gray with alpha; RGB with a tRNS color; a 2-bit palette.
    assert_eq!(
        png_rgba(&png_file(2, 1, 8, 4, false, &[], &rows(&[vec![10, 20, 30, 40]]), &[])),
        [[10, 10, 10, 20], [30, 30, 30, 40]]
    );
    let keyed =
        png_file(2, 1, 8, 2, false, &[(b"tRNS", vec![0, 1, 0, 2, 0, 3])], &rows(&[vec![1, 2, 3, 1, 2, 4]]), &[]);
    assert_eq!(png_rgba(&keyed), [[1, 2, 3, 0], [1, 2, 4, 255]]);
    let palette = (b"PLTE", vec![255, 0, 0, 0, 255, 0, 0, 0, 255]);
    let indexed =
        png_file(3, 1, 2, 3, false, &[palette.clone(), (b"tRNS", vec![128])], &rows(&[vec![0b00_01_10_00]]), &[]);
    assert_eq!(png_rgba(&indexed), [[255, 0, 0, 128], [0, 255, 0, 255], [0, 0, 255, 255]]);
    // An index past its palette: black, opaque (as libpng expands it).
    assert_eq!(png_rgba(&png_file(1, 1, 8, 3, false, &[palette], &rows(&[vec![7]]), &[])), [[0, 0, 0, 255]]);

    // Adam7-interlaced: 13 x 7, its passes' pixels where they go.
    let (w, h) = (13usize, 7usize);
    let pixel = |x: usize, y: usize| [(x * 19) as u8, (y * 36) as u8, ((x * y) % 256) as u8, (255 - x) as u8];
    let passes = [(0, 0, 8, 8), (4, 0, 8, 8), (0, 4, 4, 8), (2, 0, 4, 4), (0, 2, 2, 4), (1, 0, 2, 2), (0, 1, 1, 2)];
    let mut raw = Vec::new();
    for (x0, y0, dx, dy) in passes {
        if x0 >= w {
            continue;
        }
        for y in (y0..h).step_by(dy) {
            raw.push(0);
            for x in (x0..w).step_by(dx) {
                raw.extend_from_slice(&pixel(x, y));
            }
        }
    }
    let interlaced = png_rgba(&png_file(w as u32, h as u32, 8, 6, true, &[], &raw, &[]));
    assert!((0..h).all(|y| (0..w).all(|x| interlaced[y * w + x] == pixel(x, y))));

    // Animated: two frames, the first the default image (red); or one frame (blue) and a default image apart.
    let red = rows(&[[255, 0, 0, 255].repeat(4), [255, 0, 0, 255].repeat(4)]);
    let blue = rows(&[[0, 0, 255, 255].repeat(4), [0, 0, 255, 255].repeat(4)]);
    let fctl = |seq: u32| {
        let mut b = Vec::new();
        for v in [seq, 4, 2, 0, 0] {
            b.extend_from_slice(&v.to_be_bytes());
        }
        b.extend_from_slice(&[0, 1, 0, 10, 0, 0]);
        (b"fcTL", b)
    };
    let fdat = |seq: u32, raw: &[u8]| {
        let mut b = seq.to_be_bytes().to_vec();
        b.extend_from_slice(&zlib_stored(raw));
        (b"fdAT", b)
    };
    let actl = |frames: u32| (b"acTL", [frames.to_be_bytes(), 0u32.to_be_bytes()].concat());
    let first = png_file(4, 2, 8, 6, false, &[actl(2), fctl(0)], &red, &[fctl(1), fdat(2, &blue)]);
    assert!(png_rgba(&first).iter().all(|p| *p == [255, 0, 0, 255]));
    let apart = png_file(4, 2, 8, 6, false, &[actl(1)], &red, &[fctl(0), fdat(1, &blue)]);
    assert!(png_rgba(&apart).iter().all(|p| *p == [255, 0, 0, 255]));
}

/// JPEGs (gray, CMYK, progressive; EXIF orientation not applied, as BitmapFactory and libjpeg-turbo don't) and
/// WebPs (lossy with alpha; an animated one's first frame), 16 x 8, their halves of two colors.
#[test]
fn jpegs_and_webps_of_every_kind_are_read() {
    let halves = |name: &str| {
        let image = decode_to_image_bitmap(&data(name)).expect(name);
        assert_eq!((image.width(), image.height()), (16, 8), "{name}");
        (rgba_at(&image, 4, 4), rgba_at(&image, 12, 4))
    };
    let (left, right) = halves("gray.jpg");
    assert!(near_rgb(left, 0x404040, 2) && near_rgb(right, 0xC0C0C0, 2));
    // CMYK (Adobe's, inverted): (0, 200, 200, 40) and (200, 100, 0, 40) of 255.
    let (left, right) = halves("cmyk.jpg");
    assert!(near_rgb(left, 0xD72E2E, 3) && near_rgb(right, 0x2E83D7, 3), "{left:?} {right:?}");
    for name in ["progressive.jpg", "rotated.jpg"] {
        let (left, right) = halves(name);
        assert!(near_rgb(left, 0xD32F2F, 6) && near_rgb(right, 0x1976D2, 6), "{name}");
    }
    let (left, right) = halves("alpha_lossy.webp");
    assert!(near_rgb(left, 0xD32F2F, 6));
    assert!(near_rgb([right[0], right[1], right[2], 255], 0x1976D2, 6) && (right[3] as i32 - 128).abs() <= 1);
    let (left, right) = halves("animated.webp");
    assert!(left == [255, 0, 0, 255] && right == [0, 0, 255, 255]);
}

/// Bytes cut short anywhere, or changed, are read or not, but never take the decoder down.
#[test]
fn malformed_images_are_not_read() {
    let bmp24 = bmp(2, 2, 24, 0, &[], &[3, 2, 1, 6, 5, 4, 0, 0, 30, 20, 10, 60, 50, 40, 0, 0], 0);
    let png = encode_png(3, 2, &[9; 24]).unwrap();
    let files =
        ["halves.jpg", "halves.webp", "gray.jpg", "cmyk.jpg", "progressive.jpg", "alpha_lossy.webp", "animated.webp"]
            .map(data)
            .into_iter()
            .chain([bmp24, png]);
    for bytes in files {
        for len in 0..bytes.len() {
            let _ = decode_image(&bytes[..len], ImageRequestSize::new(4, 4, false));
        }
        for at in 0..bytes.len() {
            for flip in [0xFF, 0x80, 0x01] {
                let mut changed = bytes.clone();
                changed[at] ^= flip;
                let _ = decode_image(&changed, ImageRequestSize::default());
            }
        }
    }
    // A BMP claiming more than it has, or far more than is read.
    let mut huge = bmp(1, 1, 24, 0, &[], &[0; 4], 0);
    huge[18..22].copy_from_slice(&100_000i32.to_le_bytes());
    assert!(decode_bmp(&huge).is_none());
    let mut tall = bmp(1, 1, 24, 0, &[], &[0; 4], 0);
    tall[22..26].copy_from_slice(&i32::MIN.to_le_bytes());
    assert!(decode_bmp(&tall).is_none());
    // A PNG past what a bitmap holds: not read (nor allocated).
    let mut big = encode_png(1, 1, &[0; 4]).unwrap();
    big[16..24].copy_from_slice(&[0, 0, 0x80, 0, 0, 0, 0x80, 0]);
    let crc = crc32(&big[12..29]);
    big[29..33].copy_from_slice(&crc.to_be_bytes());
    assert!(decode_png(&big).is_none());
}

/// A camera's JPEG (stored 16 x 8, red left and blue right, EXIF orientation 6: shown turned 90° clockwise) is
/// decoded upright where the policy reads its orientation (Coil's `ExifOrientationStrategy`), as stored where it
/// doesn't, and scaled down by its upright size.
#[test]
fn exif_orientation_turns_a_picture_upright_as_asked() {
    let bytes = data("rotated.jpg");
    assert_eq!(exif_orientation(&bytes, ExifOrientationPolicy::RespectPerformant), ExifOrientation(6));
    let stored = decode_image(&bytes, ImageRequestSize::default()).unwrap();
    assert_eq!((stored.width(), stored.height()), (16, 8), "decode_image stays as stored");
    let ignored = decode_image_oriented(&bytes, ImageRequestSize::default(), ExifOrientationPolicy::Ignore).unwrap();
    assert_eq!((ignored.width(), ignored.height()), (16, 8));
    for policy in [ExifOrientationPolicy::RespectPerformant, ExifOrientationPolicy::RespectAll] {
        let upright = decode_image_oriented(&bytes, ImageRequestSize::default(), policy).unwrap();
        assert_eq!((upright.width(), upright.height()), (8, 16), "{policy:?}");
        // (turned clockwise: the stored left half, red, is the top)
        assert!(near_rgb(rgba_at(&upright, 4, 4), 0xD32F2F, 6), "{:?}", rgba_at(&upright, 4, 4));
        assert!(near_rgb(rgba_at(&upright, 4, 12), 0x1976D2, 6), "{:?}", rgba_at(&upright, 4, 12));
    }
    // Wanted 4 wide and 8 high (fitted): the upright 8 x 16 halves to it; the stored 16 x 8 would have been sampled
    // by its own sides.
    let small =
        decode_image_oriented(&bytes, ImageRequestSize::new(4, 8, false), ExifOrientationPolicy::RespectPerformant)
            .unwrap();
    assert_eq!((small.width(), small.height()), (4, 8));
}

// ---- JPEG written -------------------------------------------------------------------------------------------------

/// A photo-like picture: smooth gradients, a few hard edges and fine detail (what JPEG is for), straight RGBA.
fn photo(w: i32, h: i32) -> Vec<u8> {
    let mut rgba = Vec::with_capacity((w * h * 4) as usize);
    for y in 0..h {
        for x in 0..w {
            let (fx, fy) = (x as f32 / w as f32, y as f32 / h as f32);
            let ring = ((fx - 0.5).hypot(fy - 0.5) * 40.0).sin() * 0.5 + 0.5;
            let r = 40.0 + 180.0 * fx + 20.0 * ring;
            let g = 60.0 + 150.0 * fy;
            let b = if x > w / 2 && y > h / 3 { 220.0 } else { 90.0 + 60.0 * ring };
            rgba.extend_from_slice(&[r as u8, g as u8, b as u8, 255]);
        }
    }
    rgba
}

/// The peak signal-to-noise ratio between two pictures' RGB, in dB (infinite for the same ones).
fn psnr(a: &[u8], b: &[u8]) -> f64 {
    let (mut sum, mut n) = (0.0f64, 0usize);
    for (p, q) in a.as_chunks::<4>().0.iter().zip(b.as_chunks::<4>().0) {
        for c in 0..3 {
            let d = p[c] as f64 - q[c] as f64;
            sum += d * d;
            n += 1;
        }
    }
    let mse = sum / n as f64;
    if mse == 0.0 { f64::INFINITY } else { 10.0 * (255.0 * 255.0 / mse).log10() }
}

/// JPEG written as Android's `Bitmap.compress(JPEG, quality, out)` writes it (libjpeg's tables, scaled by the
/// quality; 4:2:0) reads back as close as its quality says: the PSNR rising with it, quality 100
/// near-lossless; the file growing with it; 4:4:4 closer still; a size not a multiple of the blocks' read whole.
#[test]
fn jpeg_round_trips_as_close_as_its_quality_says() {
    let (w, h) = (203, 141); // (not a multiple of 16 either way: the last blocks padded)
    let rgba = photo(w, h);
    let mut last = (0.0, 0);
    for (quality, least) in [(10, 27.0), (50, 35.0), (75, 38.0), (90, 40.0), (100, 42.0)] {
        let bytes = encode_jpeg(w, h, &rgba, quality).unwrap();
        assert!(bytes.starts_with(&[0xFF, 0xD8, 0xFF, 0xE0]) && bytes.ends_with(&[0xFF, 0xD9]));
        let back = decode_image(&bytes, ImageRequestSize::default()).unwrap();
        assert_eq!((back.width(), back.height()), (w, h));
        let db = psnr(&rgba, &back.pixels());
        assert!(db >= least, "quality {quality}: {db:.1} dB, at least {least} wanted");
        assert!(db > last.0 && bytes.len() > last.1, "quality {quality}: {db:.1} dB, {} bytes", bytes.len());
        last = (db, bytes.len());
    }
    // 4:4:4 at 100: near-lossless (only the DCT's rounding and the color conversion).
    let options = JpegOptions::new(100).with_subsampling(ChromaSubsampling::Yuv444);
    let full = encode_jpeg_with(w, h, &rgba, &options).unwrap();
    let back = decode_image(&full, ImageRequestSize::default()).unwrap();
    let db = psnr(&rgba, &back.pixels());
    assert!(db >= 49.0, "4:4:4 at 100: {db:.1} dB");
    // (Its frame says 1x1 sampling for Y; 4:2:0's 2x2.)
    let sof = |b: &[u8]| b.windows(2).position(|m| m == [0xFF, 0xC0]).map(|at| b[at + 11]).unwrap();
    assert_eq!((sof(&full), sof(&encode_jpeg(w, h, &rgba, 100).unwrap())), (0x11, 0x22));
    // A quality past 1-100 is kept to it; nothing for no pixels, or too many.
    assert_eq!(encode_jpeg(w, h, &rgba, 140), encode_jpeg(w, h, &rgba, 100));
    assert_eq!(encode_jpeg(w, h, &rgba, -3), encode_jpeg(w, h, &rgba, 1));
    assert!(encode_jpeg(0, 4, &[], 90).is_none() && encode_jpeg(4, 4, &[0; 60], 90).is_none());
    assert!(encode_jpeg(70000, 1, &vec![0; 70000 * 4], 90).is_none());
}

/// A bitmap compressed as Android's `Bitmap.compress` does: JPEG with no alpha (what isn't opaque over black, as
/// Android's premultiplied pixels are), PNG lossless; into a stream, or as a file's bytes.
#[test]
fn bitmaps_compress_as_android_compresses_them() {
    let mut rgba = Vec::new();
    for i in 0..32 * 16 {
        let a = if i % 32 < 16 { 255 } else { 0 };
        rgba.extend_from_slice(&[230, 40, 60, a]);
    }
    let bitmap = ImageBitmap::from_pixels(32, 16, rgba.clone()).unwrap();
    let mut out = Vec::new();
    assert!(bitmap.compress(CompressFormat::JPEG, 95, &mut out));
    let jpeg = decode_image(&out, ImageRequestSize::default()).unwrap();
    assert!(near_rgb(rgba_at(&jpeg, 4, 8), 0xE6283C, 6), "{:?}", rgba_at(&jpeg, 4, 8));
    assert!(near_rgb(rgba_at(&jpeg, 28, 8), 0x000000, 6), "{:?}", rgba_at(&jpeg, 28, 8));
    let png = bitmap.encode_to_byte_array(CompressFormat::PNG, 0).unwrap();
    assert_eq!(*decode_image(&png, ImageRequestSize::default()).unwrap().pixels(), rgba);
    // A stream that fails: false.
    struct Broken;
    impl std::io::Write for Broken {
        fn write(&mut self, _: &[u8]) -> std::io::Result<usize> {
            Err(std::io::Error::other("full"))
        }
        fn flush(&mut self) -> std::io::Result<()> {
            Ok(())
        }
    }
    assert!(!bitmap.compress(CompressFormat::PNG, 100, &mut Broken));
}

/// EXIF metadata read from a camera's JPEG goes into the JPEG written from it (APP1 first, as ExifInterface writes
/// it), its orientation set to normal once the picture was turned upright; one with no orientation gets one added
/// (a new first IFD, the rest where it was); too big a block, or what isn't TIFF, isn't taken.
#[test]
fn exif_is_carried_over_and_its_orientation_set() {
    let camera = data("rotated.jpg");
    let exif = read_exif(&camera).expect("the camera's EXIF");
    assert!(exif.starts_with(b"II") || exif.starts_with(b"MM"));
    let upright =
        decode_image_oriented(&camera, ImageRequestSize::original(), ExifOrientationPolicy::RespectAll).unwrap();
    assert_eq!((upright.width(), upright.height()), (8, 16));
    let normal = exif_with_orientation(&exif, ExifOrientation::NORMAL).unwrap();
    assert_eq!(normal.len(), exif.len());
    let options = JpegOptions::new(92).with_exif(Some(normal.clone()));
    let written = encode_jpeg_with(upright.width(), upright.height(), &upright.pixels(), &options).unwrap();
    assert!(written.starts_with(&[0xFF, 0xD8, 0xFF, 0xE1]));
    assert_eq!(read_exif(&written).as_deref(), Some(&normal[..]));
    assert_eq!(exif_orientation(&written, ExifOrientationPolicy::RespectPerformant), ExifOrientation::NORMAL);
    let shown =
        decode_image_oriented(&written, ImageRequestSize::default(), ExifOrientationPolicy::RespectAll).unwrap();
    assert_eq!((shown.width(), shown.height()), (8, 16), "not turned again");
    // Kept as it was (orientation 6) and written: read as 6.
    let kept = encode_jpeg_with(16, 8, &photo(16, 8), &JpegOptions::new(80).with_exif(Some(exif.clone()))).unwrap();
    assert_eq!(exif_orientation(&kept, ExifOrientationPolicy::RespectPerformant), ExifOrientation(6));
    // No orientation tag (a TIFF of one IFD, two entries, both byte orders): normal stays as it is; another is added.
    for little in [true, false] {
        let (p16, p32): (fn(u16) -> [u8; 2], fn(u32) -> [u8; 4]) =
            if little { (u16::to_le_bytes, u32::to_le_bytes) } else { (u16::to_be_bytes, u32::to_be_bytes) };
        let mut tiff = if little { b"II".to_vec() } else { b"MM".to_vec() };
        tiff.extend_from_slice(&p16(42));
        tiff.extend_from_slice(&p32(8));
        tiff.extend_from_slice(&p16(2));
        // (Make, ASCII, at offset 38: "KZ\0"; then Software, 0x0131, past the orientation's tag, the same)
        for tag in [0x010Fu16, 0x0131] {
            tiff.extend_from_slice(&p16(tag));
            tiff.extend_from_slice(&p16(2));
            tiff.extend_from_slice(&p32(3));
            tiff.extend_from_slice(&p32(38));
        }
        tiff.extend_from_slice(&p32(0));
        tiff.extend_from_slice(b"KZ\0");
        assert_eq!(exif_with_orientation(&tiff, ExifOrientation::NORMAL).unwrap(), tiff);
        let turned = exif_with_orientation(&tiff, ExifOrientation(8)).unwrap();
        let mut jpeg = vec![0xFF, 0xD8, 0xFF, 0xE1];
        jpeg.extend_from_slice(&(turned.len() as u16 + 8).to_be_bytes());
        jpeg.extend_from_slice(b"Exif\0\0");
        jpeg.extend_from_slice(&turned);
        assert_eq!(exif_orientation(&jpeg, ExifOrientationPolicy::RespectPerformant), ExifOrientation(8), "{little}");
        // (What the entries point to still there: the old bytes unchanged but for the header's offset.)
        assert_eq!(&turned[8..41], &tiff[8..41]);
    }
    assert!(exif_with_orientation(b"not a tiff", ExifOrientation::NORMAL).is_none());
    let huge = JpegOptions::new(90).with_exif(Some(vec![0; 70_000]));
    assert!(encode_jpeg_with(8, 8, &photo(8, 8), &huge).is_none());
    assert!(read_exif(&encode_jpeg(8, 8, &photo(8, 8), 90).unwrap()).is_none());
}

/// A photo bigger than a texture decoded at its full size when asked (BitmapFactory's `inSampleSize = 1`, Coil's
/// `maxBitmapSize(Size.ORIGINAL)`), at most MAX_IMAGE_DIMENSION each way by default (Coil's 4096 x 4096); its
/// pixels right at the far corners.
#[test]
fn a_big_photo_is_decoded_whole_when_asked() {
    let (w, h) = (8200usize, 640usize);
    let mut rgba = vec![0u8; w * h * 4];
    for y in 0..h {
        for x in 0..w {
            // (A quadrant each its own color: the far corners told apart.)
            let c: [u8; 4] = match (x < w / 2, y < h / 2) {
                (true, true) => [200, 30, 30, 255],
                (false, true) => [30, 200, 30, 255],
                (true, false) => [30, 30, 200, 255],
                (false, false) => [220, 220, 40, 255],
            };
            rgba[(y * w + x) * 4..(y * w + x) * 4 + 4].copy_from_slice(&c);
        }
    }
    let bytes = encode_jpeg(w as i32, h as i32, &rgba, 90).unwrap();
    drop(rgba);
    let whole = decode_image(&bytes, ImageRequestSize::original()).unwrap();
    assert_eq!((whole.width(), whole.height()), (8200, 640));
    for (x, y, rgb) in [(0, 0, 0xC81E1E), (8199, 0, 0x1EC81E), (0, 639, 0x1E1EC8), (8199, 639, 0xDCDC28)] {
        assert!(near_rgb(rgba_at(&whole, x, y), rgb, 8), "({x}, {y}): {:?}", rgba_at(&whole, x, y));
    }
    let shown = decode_image(&bytes, ImageRequestSize::default()).unwrap();
    assert_eq!((shown.width(), shown.height()), (2050, 160));
    let within = decode_image(&bytes, ImageRequestSize::default().with_max_size(8192, 8192)).unwrap();
    assert_eq!((within.width(), within.height()), (4100, 320));
}

// ---- The colors a file says ---------------------------------------------------------------------------------------

/// An ICC profile of Display P3's (or Adobe RGB's) colorants and one gamma (sRGB's curve for 0).
fn icc(adobe: bool, gamma: f64) -> Vec<u8> {
    let fixed = |v: f64| ((v * 65536.0).round() as i32).to_be_bytes();
    let colorants = if adobe {
        [[0.60974, 0.31111, 0.01947], [0.20528, 0.62567, 0.06087], [0.14919, 0.06322, 0.74457]]
    } else {
        [[0.51512, 0.2412, -0.00105], [0.29198, 0.69225, 0.04189], [0.1571, 0.06657, 0.78407]]
    };
    let curve: Vec<f64> =
        if gamma > 0.0 { vec![gamma] } else { vec![2.4, 1.0 / 1.055, 0.055 / 1.055, 1.0 / 12.92, 0.04045] };
    let mut tags: Vec<(&[u8], Vec<u8>)> = Vec::new();
    for (name, c) in [b"rXYZ", b"gXYZ", b"bXYZ"].into_iter().zip(colorants) {
        tags.push((name, b"XYZ \0\0\0\0".iter().copied().chain(c.into_iter().flat_map(fixed)).collect()));
    }
    for name in [b"rTRC", b"gTRC", b"bTRC"] {
        let head = [b"para\0\0\0\0\0", &[if gamma > 0.0 { 0 } else { 3u8 }, 0, 0][..]].concat();
        tags.push((name, head.into_iter().chain(curve.iter().copied().flat_map(fixed)).collect()));
    }
    let mut p = vec![0u8; 128];
    p[16..24].copy_from_slice(b"RGB XYZ ");
    p[36..40].copy_from_slice(b"acsp");
    p.extend((tags.len() as u32).to_be_bytes());
    let mut at = 132 + tags.len() * 12;
    for (name, data) in &tags {
        p.extend(*name);
        p.extend((at as u32).to_be_bytes());
        p.extend((data.len() as u32).to_be_bytes());
        at += data.len();
    }
    tags.iter().for_each(|(_, data)| p.extend(data));
    p
}

fn iccp(profile: &[u8]) -> (&'static [u8; 4], Vec<u8>) {
    (b"iCCP", [b"p\0\0", &zlib_stored(profile)[..]].concat())
}

fn chrm(values: [u32; 8]) -> (&'static [u8; 4], Vec<u8>) {
    (b"cHRM", values.iter().flat_map(|v| v.to_be_bytes()).collect())
}

/// White, red, green and blue of Display P3.
const P3_CHRM: [u32; 8] = [31270, 32900, 68000, 32000, 26500, 69000, 15000, 6000];

/// A 1 x 1 PNG of this color, these chunks before it.
fn one(rgb: [u8; 3], before: &[(&[u8; 4], Vec<u8>)]) -> Vec<u8> {
    png_file(1, 1, 8, 2, false, before, &rows(&[rgb.to_vec()]), &[])
}

/// What its file has of the pixel, what is read of it, and the space it says.
fn decoded(file: &[u8]) -> ([u8; 3], [u8; 3], String) {
    let bitmap = decode_to_image_bitmap(file).expect("an image");
    let (_, raw, _, _) = bitmap.cpu_copy();
    let read = bitmap.pixels();
    assert_eq!(argb_at(&bitmap, 0, 0) & 0xFF_FFFF, u32::from_be_bytes([0, read[0], read[1], read[2]]));
    assert_eq!(bitmap.plain().cpu_copy().1, read);
    ([raw[0], raw[1], raw[2]], [read[0], read[1], read[2]], bitmap.color_space().name().to_string())
}

#[test]
fn a_png_is_in_the_colors_its_chunks_say_by_the_specifications_order() {
    let color = [200, 100, 50];
    // Display P3 (200, 100, 50) is sRGB (214.9, 92.6, 31.0) (CSS Color 4's conversion).
    let p3 = (color, [215, 93, 31], "Display P3".to_string());
    let srgb = (color, color, "sRGB IEC61966-2.1".to_string());
    let cicp = |p: u8, t: u8| (b"cICP", vec![p, t, 0, 1]);
    let srgb_chunk = || (b"sRGB", vec![0]);
    for (before, want) in [
        (vec![iccp(&icc(false, 0.0))], &p3),
        (vec![cicp(12, 13)], &p3),
        (vec![gama(45455), chrm(P3_CHRM)], &p3),
        (vec![chrm(P3_CHRM)], &p3),
        // The first that says something.
        (vec![cicp(1, 13), iccp(&icc(false, 0.0))], &srgb),
        (vec![cicp(2, 2), iccp(&icc(false, 0.0))], &p3),
        (vec![gama(100000), srgb_chunk(), iccp(&icc(false, 0.0))], &p3),
        (vec![gama(100000), chrm(P3_CHRM), srgb_chunk()], &srgb),
        // Nothing to go by: as without them.
        (vec![iccp(b"not a profile")], &srgb),
        (vec![(b"iCCP", b"p\0\0broken".to_vec())], &srgb),
        (vec![chrm([0; 8])], &srgb),
        (vec![chrm([31270, 32900, 64000, 33000, 30000, 60000, 15000, 6000])], &srgb),
    ] {
        assert_eq!(&decoded(&one(color, &before)), want, "{before:?}");
    }
    // The public decoder of PNGs gives sRGB.
    assert_eq!(png_rgba(&one(color, &[cicp(12, 13)])), [[215, 93, 31, 255]]);
    // 16 bits: the curve from all of them. Linear light 0x0101 / 65535 is 0.0039: sRGB's 12.6 of 255.
    let linear = png_file(1, 1, 16, 2, false, &[cicp(1, 8)], &rows(&[be16(&[0x0101, 0x8000, 0xFFFF])]), &[]);
    assert_eq!(decoded(&linear).1, [13, 188, 255]);
    let wide = png_file(1, 1, 16, 2, false, &[cicp(12, 13)], &rows(&[be16(&[200 * 257, 100 * 257, 50 * 257])]), &[]);
    assert_eq!(decoded(&wide), p3);
    // PQ's 203 cd/m² (0.5807) is near white, tone mapped under it; gray stays gray.
    let pq = decoded(&one([148; 3], &[cicp(9, 16)])).1;
    assert!(pq[0] == pq[1] && pq[1] == pq[2] && (190..255).contains(&pq[0]), "{pq:?}");
}

#[test]
fn raw_pixels_come_in_a_color_space_or_a_profile() {
    let color = vec![200, 100, 50, 255];
    let of = |space: &Rgb| ImageBitmap::from_pixels_with_color_space(1, 1, color.clone(), space).unwrap();
    let p3 = of(&ColorSpaces::DisplayP3);
    assert_eq!((rgba_at(&p3, 0, 0), &p3.cpu_copy().1[..]), ([215, 93, 31, 255], &color[..]));
    assert!(same_space(p3.color_space(), &ColorSpaces::DisplayP3));
    let by_profile = ImageBitmap::from_pixels_with_icc_profile(1, 1, color.clone(), &icc(false, 0.0)).unwrap();
    assert_eq!(rgba_at(&by_profile, 0, 0), [215, 93, 31, 255]);
    assert!(same_space(by_profile.color_space(), &ColorSpaces::DisplayP3));
    // Another curve: the same as the same colors by a profile.
    let adobe = ImageBitmap::from_pixels_with_icc_profile(1, 1, color.clone(), &icc(true, 2.2)).unwrap();
    assert!(
        rgba_at(&of(&ColorSpaces::AdobeRgb), 0, 0).iter().zip(rgba_at(&adobe, 0, 0)).all(|(a, b)| a.abs_diff(b) < 2)
    );
    assert_eq!(rgba_at(&of(&ColorSpaces::LinearSrgb), 0, 0), [229, 168, 122, 255]);
    // sRGB, nothing that can be used, too few pixels: as from_pixels.
    for plain in [
        of(&ColorSpaces::Srgb),
        ImageBitmap::from_pixels_with_icc_profile(1, 1, color.clone(), b"not a profile").unwrap(),
    ] {
        assert!(plain.colors().is_none() && plain.pixels()[..] == color[..]);
        assert!(same_space(plain.color_space(), &ColorSpaces::Srgb));
    }
    assert!(ImageBitmap::from_pixels_with_color_space(2, 1, color.clone(), &ColorSpaces::DisplayP3).is_none());
    assert!(of(&ColorSpaces::Bt2020Pq).colors().is_none());
}

#[test]
fn a_profile_that_inflates_without_end_is_left_out() {
    // 64 MB of zeros claimed to be a profile, deflated to KB by the encoder's own chunk.
    let mut file = Vec::new();
    let mut info = png::Info::with_size(1, 1);
    info.color_type = png::ColorType::Rgb;
    info.icc_profile = Some(vec![0u8; 64 << 20].into());
    let mut writer = png::Encoder::with_info(&mut file, info).unwrap().write_header().unwrap();
    writer.write_image_data(&[200, 100, 50]).unwrap();
    writer.finish().unwrap();
    assert!(file.len() < 1 << 20);
    assert_eq!(decoded(&file).1, [200, 100, 50]);
}

/// `jpeg` with `profile` in APP2 segments of at most `part` bytes each.
fn with_profile(jpeg: &[u8], profile: &[u8], part: usize) -> Vec<u8> {
    let parts: Vec<&[u8]> = profile.chunks(part).collect();
    let mut out = jpeg[..2].to_vec();
    for (i, data) in parts.iter().enumerate() {
        out.extend([0xFF, 0xE2]);
        out.extend((data.len() as u16 + 16).to_be_bytes());
        out.extend(b"ICC_PROFILE\0");
        out.extend([i as u8 + 1, parts.len() as u8]);
        out.extend(*data);
    }
    out.extend(&jpeg[2..]);
    out
}

#[test]
fn a_jpegs_profile_is_kept_through_scaling_and_turning() {
    let rgba: Vec<u8> = (0..32 * 16).flat_map(|i| [200, (i % 32 * 4) as u8 + 60, 50, 255]).collect();
    let options = JpegOptions::new(95);
    let jpeg = encode_jpeg_with(32, 16, &rgba, &options).unwrap();
    let plain = decode_to_image_bitmap(&jpeg).unwrap();
    let p3 = with_profile(&jpeg, &icc(false, 0.0), 100);
    for size in [
        ImageRequestSize::default(),
        ImageRequestSize::new(8, 4, true),
        ImageRequestSize::new(8, 4, true).with_jpeg_dct_scaling(true),
    ] {
        let (a, b) = (decode_image(&jpeg, size).unwrap(), decode_image(&p3, size).unwrap());
        // The same bytes, in other colors.
        assert!(a.cpu_copy().1 == b.cpu_copy().1 && a.colors().is_none() && b.colors().is_some());
        assert!(same_space(b.color_space(), &ColorSpaces::DisplayP3) && b.pixels()[0] > a.pixels()[0]);
    }
    let half = scale_down(&decode_to_image_bitmap(&p3).unwrap(), 2);
    assert!(half.width() == 16 && half.colors().is_some());
    // Adobe RGB's gamma made sRGB's curve as it is decoded.
    let adobe = decode_to_image_bitmap(&with_profile(&jpeg, &icc(true, 2.19921875), 60000)).unwrap();
    assert!(same_space(adobe.color_space(), &ColorSpaces::AdobeRgb));
    assert!(adobe.cpu_copy().1 != plain.cpu_copy().1);
    // Drawn into: sRGB from then on, what it held with it.
    let drawn = decode_to_image_bitmap(&p3).unwrap();
    let before = drawn.pixels();
    drawn.drawn_on_renderer();
    assert!(drawn.colors().is_none() && drawn.cpu_copy().1 == before);
    let stored = decode_to_image_bitmap(&p3).unwrap();
    stored.store(&rgba, true);
    assert!(stored.colors().is_none() && stored.pixels()[..] == rgba[..]);
}

#[test]
fn a_webps_profile_is_read() {
    let mut vp8l = Vec::new();
    image_webp::WebPEncoder::new(&mut vp8l).encode(&[200, 100, 50], 1, 1, image_webp::ColorType::Rgb8).unwrap();
    assert_eq!(decoded(&vp8l).1, [200, 100, 50]);
    let mut encoder_out = Vec::new();
    let mut encoder = image_webp::WebPEncoder::new(&mut encoder_out);
    encoder.set_icc_profile(icc(false, 0.0));
    encoder.encode(&[200, 100, 50], 1, 1, image_webp::ColorType::Rgb8).unwrap();
    assert_eq!(decoded(&encoder_out), ([200, 100, 50], [215, 93, 31], "Display P3".to_string()));

    // An animated one's frames: carried as the first one's where the curve is sRGB's, given that curve where not.
    let file = data("animated.webp");
    let frame = |gamma: f64| {
        let mut profile = icc(false, gamma);
        profile.resize(profile.len().next_multiple_of(2), 0);
        let size = (profile.len() as u32).to_le_bytes();
        let file = [&file[..30], b"ICCP", &size, &profile, &file[30..]].concat();
        let image = decode_image(&file, ImageRequestSize::default().with_allow_animation(true)).unwrap();
        let animation = image.animation().unwrap();
        assert!(animation.colors().is_some() && animation.colors() == image.colors());
        let first = animation.frames().next_frame().unwrap().rgba;
        assert!(first == *image.cpu_copy().1);
        first
    };
    let plain = decode_to_image_bitmap(&file).unwrap().pixels();
    assert!(frame(0.0) == *plain && frame(1.8) == *plain); // (0 and 255 only: the same on any curve)
}

// ---- Gain maps ----------------------------------------------------------------------------------------------------

/// A JPEG marker segment.
fn segment(marker: u8, parts: &[&[u8]]) -> Vec<u8> {
    let data = parts.concat();
    let mut out = vec![0xFF, marker];
    out.extend((data.len() as u16 + 2).to_be_bytes());
    out.extend(data);
    out
}

/// `jpeg` with `segments` after its start.
fn with_segments(jpeg: &[u8], segments: &[Vec<u8>]) -> Vec<u8> {
    [&jpeg[..2], &segments.concat(), &jpeg[2..]].concat()
}

const XMP: &[u8] = b"http://ns.adobe.com/xap/1.0/\0";

#[derive(Clone, Copy, PartialEq, Debug)]
enum Found {
    Mpf,
    Container,
}

/// An Ultra HDR JPEG: `picture` (with `more` segments), then `map`, found as `by` says, with a trailer after it.
fn ultra_hdr(picture: &[u8], map: &[u8], by: Found, more: &[Vec<u8>]) -> Vec<u8> {
    let trailer = b"a motion photo's video";
    let mut segments = more.to_vec();
    if by == Found::Container {
        let xmp = format!(
            r#"<rdf:li><Container:Item Item:Semantic="Primary" Item:Mime="image/jpeg"/></rdf:li>
            <rdf:li><Container:Item Item:Semantic="GainMap" Item:Mime="image/jpeg" Item:Length="{}"/></rdf:li>
            <rdf:li><Container:Item Item:Semantic="MotionPhoto" Item:Length="{}"/></rdf:li>"#,
            map.len(),
            trailer.len()
        );
        segments.push(segment(0xE1, &[XMP, xmp.as_bytes()]));
    } else {
        // (a big-endian TIFF structure: a directory of one entry, the pictures' 16 bytes each after it)
        let mut tiff = b"MM\0\x2a\0\0\0\x08\0\x01\xb0\x02\0\x07\0\0\0\x20\0\0\0\x1a\0\0\0\0".to_vec();
        tiff.resize(26 + 32, 0);
        let before: usize = segments.iter().map(Vec::len).sum();
        let start = 2 + before + 4 + 4; // (the structure's place in the file)
        let at = (picture.len() + before + 4 + 4 + tiff.len() - start) as u32;
        tiff[26 + 16 + 4..][..4].copy_from_slice(&(map.len() as u32).to_be_bytes());
        tiff[26 + 16 + 8..][..4].copy_from_slice(&at.to_be_bytes());
        segments.push(segment(0xE2, &[b"MPF\0", &tiff]));
    }
    [&with_segments(picture, &segments), map, trailer].concat()
}

/// A gain map's JPEG, brighter to the right, as Adobe's metadata says.
fn gain_map(w: i32, h: i32) -> Vec<u8> {
    let rgba: Vec<u8> = (0..w * h).flat_map(|i| [(i % w * 255 / (w - 1)) as u8; 3].into_iter().chain([255])).collect();
    let xmp = br#"<rdf:Description xmlns:hdrgm="http://ns.adobe.com/hdr-gain-map/1.0/" hdrgm:Version="1.0"
        hdrgm:GainMapMin="0" hdrgm:GainMapMax="2" hdrgm:HDRCapacityMin="0" hdrgm:HDRCapacityMax="3"/>"#;
    with_segments(&encode_jpeg(w, h, &rgba, 100).unwrap(), &[segment(0xE1, &[XMP, xmp])])
}

#[test]
fn an_ultra_hdr_jpegs_gain_map_comes_with_it_where_hdr_is_allowed() {
    let picture = encode_jpeg(64, 32, &[128u8; 64 * 32 * 4], 95).unwrap();
    let map = gain_map(32, 16);
    let hdr = ImageRequestSize::default().with_allow_hdr(true);
    for by in [Found::Mpf, Found::Container] {
        let file = ultra_hdr(&picture, &map, by, &[]);
        assert!(!decode_image(&file, ImageRequestSize::default()).unwrap().has_gainmap(), "not asked for");
        let image = decode_image(&file, hdr).unwrap();
        let g = image.gainmap().unwrap_or_else(|| panic!("{by:?}: no gain map"));
        assert_eq!((g.gainmap_contents.width(), g.gainmap_contents.height()), (32, 16));
        assert!(rgba_at(&g.gainmap_contents, 0, 8)[0] < 5 && rgba_at(&g.gainmap_contents, 31, 8)[0] > 250);
        assert_eq!((g.ratio_min, g.ratio_max, g.gamma), ([1.0; 3], [4.0; 3], [1.0; 3]));
        assert_eq!((g.epsilon_sdr, g.epsilon_hdr), ([1.0 / 64.0; 3], [1.0 / 64.0; 3]));
        assert_eq!((g.min_display_ratio_for_hdr_transition, g.display_ratio_for_full_hdr), (1.0, 8.0));
        assert!(g.alternative_image_primaries.is_none());
        assert!(image.pixels() == decode_to_image_bitmap(&picture).unwrap().pixels(), "the SDR picture as it is");
        assert_eq!(decode_gainmap(&file).map(|g| g.ratio_max), Some([4.0; 3]));
        // Scaled down with its picture, either way.
        for dct in [false, true] {
            let size = ImageRequestSize::new(16, 8, true).with_allow_hdr(true).with_jpeg_dct_scaling(dct);
            let small = decode_image(&file, size).unwrap();
            let g = small.gainmap().unwrap().gainmap_contents;
            assert_eq!((small.width(), g.width(), g.height()), (16, 8, 4));
            assert!(scale_down(&small, 2).has_gainmap());
        }
        // And turned with it: a quarter clockwise, its bright side at the bottom.
        let exif = b"Exif\0\0MM\0\x2a\0\0\0\x08\0\x01\x01\x12\0\x03\0\0\0\x01\0\x06\0\0\0\0\0\0";
        let turned = ultra_hdr(&picture, &map, by, &[segment(0xE1, &[exif])]);
        let image = decode_image_oriented(&turned, hdr, ExifOrientationPolicy::RespectPerformant).unwrap();
        let g = image.gainmap().unwrap().gainmap_contents;
        assert_eq!((image.width(), image.height(), g.width(), g.height()), (32, 64, 16, 32));
        assert!(rgba_at(&g, 8, 0)[0] < 5 && rgba_at(&g, 8, 31)[0] > 250);
    }
}

#[test]
fn a_broken_gain_map_leaves_the_sdr_picture() {
    let picture = encode_jpeg(64, 32, &[128u8; 64 * 32 * 4], 95).unwrap();
    let hdr = ImageRequestSize::default().with_allow_hdr(true);
    // Bigger than its picture and than a picture to show: not decoded.
    let big = ultra_hdr(&picture, &gain_map(4104, 16), Found::Mpf, &[]);
    assert!(!decode_image(&big, hdr).unwrap().has_gainmap());
    for by in [Found::Mpf, Found::Container] {
        let file = ultra_hdr(&picture, &gain_map(32, 16), by, &[]);
        let head = file.len() - picture.len();
        // Any byte of the metadata another, and the file cut anywhere: never a panic, the picture there if it is whole.
        for i in 2..head.min(700) {
            let mut other = file.clone();
            other[i] = !other[i];
            let _ = decode_image(&other, hdr);
        }
        for n in (0..file.len()).step_by(7) {
            let _ = (decode_image(&file[..n], hdr), decode_gainmap(&file[..n]));
        }
    }
}

/// A JPEG's segments up to its scan: their places (of the 0xFF), markers and contents.
fn segments_of(b: &[u8]) -> Vec<(usize, u8, &[u8])> {
    assert_eq!(b[..2], [0xFF, 0xD8]);
    let (mut at, mut out) = (2, Vec::new());
    loop {
        assert_eq!(b[at], 0xFF, "a marker at {at}");
        let length = u16::from_be_bytes([b[at + 2], b[at + 3]]) as usize;
        out.push((at, b[at + 1], &b[at + 4..at + 2 + length]));
        if b[at + 1] == 0xDA {
            return out;
        }
        at += 2 + length;
    }
}

fn be(b: &[u8], at: usize) -> usize {
    u32::from_be_bytes(b[at..at + 4].try_into().unwrap()) as usize
}

/// A map of these pixels: 1.57 stops, as a phone's camera writes it.
fn a_gainmap(w: i32, h: i32, pixel: impl Fn(i32) -> [u8; 3]) -> Gainmap {
    let rgba = (0..w * h).flat_map(|i| pixel(i % w * 255 / (w - 1)).into_iter().chain([255])).collect();
    let mut map = Gainmap::new(ImageBitmap::from_pixels(w, h, rgba).unwrap());
    map.ratio_max = [2.967_75; 3];
    map.display_ratio_for_full_hdr = 2.967_75;
    map
}

/// The numbers alike to a millionth (a file holds their logarithms).
fn same_numbers(a: &Gainmap, b: &Gainmap) {
    let all = |g: &Gainmap| {
        let mut v = [g.ratio_min, g.ratio_max, g.gamma, g.epsilon_sdr, g.epsilon_hdr].concat();
        v.extend([g.min_display_ratio_for_hdr_transition, g.display_ratio_for_full_hdr]);
        v
    };
    assert!(all(a).iter().zip(all(b)).all(|(a, b)| (a - b).abs() <= 1e-6 * a.abs().max(1.0)), "{a:?} {b:?}");
    assert_eq!(a.alternative_image_primaries, b.alternative_image_primaries);
}

/// An Ultra HDR JPEG as Android's format and CIPA DC-007 say, byte by byte: what finds the map, and what describes it.
#[test]
fn a_gain_map_is_written_as_the_specifications_say() {
    let (w, h) = (64, 48);
    let rgba = photo(w, h);
    let exif = b"MM\0\x2a\0\0\0\x08\0\x01\x01\x12\0\x03\0\0\0\x01\0\x01\0\0\0\0\0\0".to_vec();
    let plain = JpegOptions::new(90).with_exif(Some(exif.clone()));
    let sdr = encode_jpeg_with(w, h, &rgba, &plain).unwrap();
    let map = a_gainmap(32, 24, |v| [v as u8; 3]);
    let profile = icc(false, 0.0);
    let options = plain.clone().with_icc_profile(Some(profile.clone())).with_gainmap(Some(map.clone()));
    let file = encode_jpeg_with(w, h, &rgba, &options).unwrap();

    // The picture: EXIF first, JFIF, XMP, the profile, ISO's version, the directory; then as without them.
    let segments = segments_of(&file);
    let heads: Vec<(u8, &[u8])> = segments.iter().take(6).map(|(_, m, s)| (*m, &s[..4])).collect();
    let want: [(u8, &[u8]); 6] =
        [(0xE1, b"Exif"), (0xE0, b"JFIF"), (0xE1, b"http"), (0xE2, b"ICC_"), (0xE2, b"urn:"), (0xE2, b"MPF\0")];
    assert_eq!(heads, want);
    assert_eq!(segments[4].2, b"urn:iso:std:iso:ts:21496:-1\0\0\0\0\0");
    let added: usize = segments[2..6].iter().map(|(_, _, s)| s.len() + 4).sum();
    let start = segments[2].0;
    let first = sdr.len() + added;
    assert_eq!([&file[..start], &file[start + added..first]].concat(), sdr, "the SDR JPEG but for what was added");

    // The directory: a big-endian TIFF structure, its places counted from its first byte.
    let (at, _, mpf) = segments[5];
    let (tiff, tiff_at) = (&mpf[4..], at + 8);
    assert_eq!(tiff.len(), 82);
    assert_eq!(tiff[..10], *b"MM\0\x2a\0\0\0\x08\0\x03");
    assert_eq!(tiff[10..22], *b"\xb0\0\0\x07\0\0\0\x040100");
    assert_eq!(tiff[22..34], *b"\xb0\x01\0\x04\0\0\0\x01\0\0\0\x02");
    assert_eq!(tiff[34..46], *b"\xb0\x02\0\x07\0\0\0\x20\0\0\0\x32");
    assert_eq!(tiff[46..50], [0; 4]);
    assert_eq!([0, 4, 8, 12].map(|i| be(tiff, 50 + i)), [0x03_0000, first, 0, 0]);
    assert_eq!([0, 4, 8, 12].map(|i| be(tiff, 66 + i)), [0, file.len() - first, first - tiff_at, 0]);
    assert!(file[..first].ends_with(&[0xFF, 0xD9]));

    // The container's directory: the map is the file's last bytes.
    let xmp = std::str::from_utf8(segments[2].2).unwrap();
    let length = format!("Item:Semantic=\"GainMap\" Item:Mime=\"image/jpeg\" Item:Length=\"{}\"", file.len() - first);
    assert!(xmp.contains(&length) && xmp.contains("hdrgm:Version=\"1.0\""), "{xmp}");

    // The map: a gray JPEG with both metadata.
    let gains = &file[first..];
    assert!(gains.ends_with(&[0xFF, 0xD9]));
    let segments = segments_of(gains);
    assert_eq!(segments.iter().map(|s| s.1).collect::<Vec<_>>(), [0xE0, 0xE1, 0xE2, 0xDB, 0xC0, 0xC4, 0xDA]);
    let xmp = std::str::from_utf8(segments[1].2).unwrap();
    for said in ["GainMapMin=\"0\"", "Gamma=\"1\"", "OffsetSDR=\"0\"", "HDRCapacityMin=\"0\"", "IsHDR=\"False\""] {
        assert!(xmp.contains(said), "{said}: {xmp}");
    }
    let iso = segments[2].2;
    assert_eq!(iso[..33], *b"urn:iso:std:iso:ts:21496:-1\0\0\0\0\0\x40");
    let values: Vec<f64> = (33..iso.len()).step_by(8).map(|i| be(iso, i) as f64 / be(iso, i + 4) as f64).collect();
    let stops = 2.967_75f64.log2();
    let want = [0.0, stops, 0.0, stops, 1.0, 0.0, 0.0];
    assert!(values.len() == 7 && values.iter().zip(want).all(|(a, b)| (a - b).abs() < 1e-6), "{values:?}");
    assert_eq!(segments[4].2, [8, 0, 24, 0, 32, 1, 1, 0x11, 0], "one component");

    // Read back: by the directory, by the container alone, by Adobe's metadata alone; the EXIF and the profile too.
    let without = |name: &[u8]| {
        let mut other = file.clone();
        while let Some(i) = other.windows(name.len()).position(|b| b == name) {
            other[i] ^= 0x20;
        }
        other
    };
    for (how, file) in [
        ("both", file.clone()),
        ("no MPF", without(b"MPF\0")),
        ("no container", without(b"Container:Item ")),
        ("no ISO", without(b"urn:iso")),
        ("no Adobe", without(b"hdr-gain-map")),
    ] {
        let back = decode_gainmap(&file).unwrap_or_else(|| panic!("{how}: no map"));
        same_numbers(&back, &map);
        assert!(psnr(&back.gainmap_contents.pixels(), &map.gainmap_contents.pixels()) > 40.0, "{how}");
    }
    assert!(read_exif(&file) == Some(exif) && read_icc_profile(&file) == Some(profile));
    // What knows nothing of it: the SDR picture.
    let shown = decode_to_image_bitmap(&file).unwrap();
    assert!(!shown.has_gainmap() && shown.cpu_copy().1 == decode_to_image_bitmap(&sdr).unwrap().cpu_copy().1);
}

/// JPEGs without a profile or a gain map: the very bytes the encoder wrote before it knew them (FNV-1a of them).
#[test]
fn jpegs_without_them_are_as_they_were() {
    let fnv = |b: &[u8]| b.iter().fold(0xcbf2_9ce4_8422_2325u64, |h, b| (h ^ *b as u64).wrapping_mul(0x100_0000_01b3));
    let rgba: Vec<u8> = (0..61 * 45 * 4).map(|i: u32| (i.wrapping_mul(i / 7 + 13) >> 3) as u8).collect();
    let plain = JpegOptions::new(83);
    let full = plain.clone().with_subsampling(ChromaSubsampling::Yuv444).with_exif(Some(b"MM\0\x2a".to_vec()));
    let got = [plain, full].map(|o| fnv(&encode_jpeg_with(61, 45, &rgba, &o).unwrap()));
    assert_eq!(got, [0xbf854433aa336f83, 0x376442a368d93f4c]);
}

/// Gains a channel, in other primaries, for a photo scaled down under its map; and what no reader would take.
#[test]
fn gain_maps_of_colors_are_written_and_impossible_ones_are_not() {
    let rgba = photo(16, 16);
    let mut map = a_gainmap(40, 20, |v| [v as u8, 255 - v as u8, 128]);
    map.ratio_min = [0.5, 1.0, 1.0];
    map.ratio_max = [2.0, 4.0, 8.0];
    map.gamma = [1.0, 0.5, 2.0];
    map.epsilon_hdr = [1.0 / 64.0; 3];
    let write = |map: &Gainmap| encode_jpeg_with(16, 16, &rgba, &JpegOptions::new(100).with_gainmap(Some(map.clone())));
    for primaries in [None, Some(&ColorSpaces::Srgb), Some(&ColorSpaces::DisplayP3), Some(&ColorSpaces::Bt2020)] {
        let primaries = primaries.map(|p| GainmapPrimaries(std::sync::Arc::new((*p).clone())));
        let map = Gainmap { alternative_image_primaries: primaries, ..map.clone() };
        let back = decode_gainmap(&write(&map).unwrap()).unwrap();
        same_numbers(&back, &map);
        assert!(psnr(&back.gainmap_contents.pixels(), &map.gainmap_contents.pixels()) > 38.0);
        // Written again: no further off.
        same_numbers(&decode_gainmap(&write(&back).unwrap()).unwrap(), &map);
    }
    let big = ImageBitmap::from_pixels(4104, 1, vec![9; 4104 * 4]).unwrap();
    for broken in [
        Gainmap { gamma: [0.0; 3], ..map.clone() },
        Gainmap { ratio_max: [f32::NAN; 3], ..map.clone() },
        Gainmap { ratio_min: [3.0; 3], ..map.clone() },
        Gainmap { min_display_ratio_for_hdr_transition: 0.5, ..map.clone() },
        map.clone().with_gainmap_contents(big),
    ] {
        assert!(write(&broken).is_none(), "{broken:?}");
    }
}

/// A profile of any length is written in as many segments as it takes; a bitmap's pixels are made its colors.
#[test]
fn a_profile_is_written_and_a_bitmaps_pixels_are_made_its_colors() {
    let rgba = photo(16, 16);
    let with =
        |profile: Vec<u8>| encode_jpeg_with(16, 16, &rgba, &JpegOptions::new(90).with_icc_profile(Some(profile)));
    for (length, parts) in [(1, 1), (65519, 1), (65520, 2), (200_000, 4), (65519 * 255, 255)] {
        let profile: Vec<u8> = (0..length).map(|i| (i % 251) as u8).collect();
        let file = with(profile.clone()).unwrap();
        let said: Vec<[u8; 2]> = segments_of(&file)
            .iter()
            .filter_map(|(_, _, s)| s.strip_prefix(b"ICC_PROFILE\0").map(|s| [s[0], s[1]]))
            .collect();
        assert_eq!(said, (1..=parts).map(|n| [n as u8, parts as u8]).collect::<Vec<_>>());
        assert!(read_icc_profile(&file) == Some(profile));
    }
    assert!(with(Vec::new()).is_none() && with(vec![0; 65519 * 255 + 1]).is_none());

    let flat = |p: [u8; 4]| p.repeat(16 * 16);
    let options = |profile| JpegOptions::new(100).with_icc_profile(Some(profile));
    let p3 = ImageBitmap::from_pixels_with_color_space(16, 16, flat([200, 100, 50, 255]), &ColorSpaces::DisplayP3);
    let p3 = p3.unwrap();
    let close = |a: &ImageBitmap, want: [u8; 3]| {
        let got = &a.cpu_copy().1[..3];
        assert!(got.iter().zip(want).all(|(a, b)| a.abs_diff(b) <= 2), "{got:?} {want:?}");
    };
    // Display P3 to Display P3: the bytes as they are. No profile: sRGB (as ever). sRGB's into P3, and back as it was.
    let written = decode_to_image_bitmap(&p3.encode_jpeg(&options(icc(false, 0.0))).unwrap()).unwrap();
    close(&written, [200, 100, 50]);
    assert!(same_space(written.color_space(), &ColorSpaces::DisplayP3));
    close(&decode_to_image_bitmap(&p3.encode_jpeg(&JpegOptions::new(100)).unwrap()).unwrap(), [215, 93, 31]);
    let srgb = ImageBitmap::from_pixels(16, 16, flat([215, 93, 31, 255])).unwrap();
    close(&decode_to_image_bitmap(&srgb.encode_jpeg(&options(icc(false, 0.0))).unwrap()).unwrap(), [200, 100, 50]);
    // Into Adobe RGB, whose curve isn't sRGB's: the same color when read.
    let adobe = decode_to_image_bitmap(&srgb.encode_jpeg(&options(icc(true, 2.19921875))).unwrap()).unwrap();
    assert!(same_space(adobe.color_space(), &ColorSpaces::AdobeRgb));
    assert!(
        adobe.pixels()[..3].iter().zip([215, 93, 31]).all(|(a, b)| a.abs_diff(b) <= 3),
        "{:?}",
        &adobe.pixels()[..3]
    );
    // One that says nothing is taken as sRGB, as in a file that is decoded.
    let unknown = srgb.encode_jpeg(&options(vec![0; 200])).unwrap();
    assert!(read_icc_profile(&unknown) == Some(vec![0; 200]));
    close(&decode_to_image_bitmap(&unknown).unwrap(), [215, 93, 31]);

    // Gains a channel are for the bitmap's own primaries: said where others are written.
    let map = a_gainmap(8, 8, |v| [v as u8, 0, 0]);
    let alternative = |options: JpegOptions| {
        let file = p3.encode_jpeg(&options.with_gainmap(Some(map.clone()))).unwrap();
        decode_gainmap(&file).unwrap().alternative_image_primaries
    };
    assert!(alternative(options(icc(false, 0.0))).is_none());
    assert_eq!(alternative(JpegOptions::new(100)).unwrap().0.primaries(), ColorSpaces::DisplayP3.primaries());
}
