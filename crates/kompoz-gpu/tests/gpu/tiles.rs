//! Bitmaps bigger than a texture (Android's `Bitmap.createBitmap(w, h)` + `Canvas(bitmap)` at a photo's size): drawn
//! into, kept, read back and drawn in tiles, and what that makes against what one texture of all of it makes — tiles
//! made small here ([`Renderer::set_max_tile_size`]) so that one texture can hold the same bitmap to compare with.

use crate::fonts::{Font, text};
use crate::harness::{Gpu, near, render_by};
use crate::scenes::{oval, star, xywh};
use kompoz_gpu::Renderer;
use kompoz_gpu::device::ClearColor;
use kompoz_gpu::renderer::RendererBitmaps;
use kompoz_graphics::colorspace::ColorSpaces;
use kompoz_graphics::{
    Color, FilterQuality, ImageBitmap, ImageBitmapConfig, IntOffset, IntSize, LinearGradientShader, Offset,
    PathFillType, Rect, TileMode,
};
use kompoz_ui::draw::{BitmapRenderer, Canvas, Paint, PaintingStyle, Picture, set_bitmap_renderer};
use kompoz_ui::graphics_context::{ClipOp, GraphicsContext};
use std::cell::RefCell;
use std::rc::Rc;

/// A renderer of its own drawing into bitmaps (kompoz-ui's bitmap renderer while it lives).
struct Bitmaps {
    renderer: Rc<RefCell<Renderer>>,
}

impl Bitmaps {
    fn new(g: &Gpu) -> Bitmaps {
        let renderer = Rc::new(RefCell::new(Renderer::new(Box::new(g.device.clone())).expect("a renderer")));
        set_bitmap_renderer(Some(RendererBitmaps::new(&renderer) as Rc<dyn BitmapRenderer>));
        Bitmaps { renderer }
    }

    /// Tiles of at most `size` px from now on.
    fn tiles(&self, size: i32) {
        self.renderer.borrow_mut().set_max_tile_size(size);
    }

    fn done(self) {
        set_bitmap_renderer(None);
        let mut r = self.renderer.borrow_mut();
        r.device_mut().begin_frame();
        r.end_frame();
        r.device_mut().end_frame(false);
    }
}

/// A photo-like picture (gradients and a checker of fine detail), straight RGBA, opaque.
fn photo(w: i32, h: i32) -> ImageBitmap {
    let mut rgba = Vec::with_capacity((w * h * 4) as usize);
    for y in 0..h {
        for x in 0..w {
            let fine = if (x / 3 + y / 3) % 2 == 0 { 40 } else { 0 };
            rgba.extend_from_slice(&[(x * 200 / w + fine) as u8, (y * 220 / h) as u8, (120 + fine) as u8, 255]);
        }
    }
    ImageBitmap::from_pixels(w, h, rgba).unwrap()
}

/// How two pictures' pixels (straight RGBA) differ, premultiplied as the renderer has them (a faint pixel's color,
/// divided by its alpha, is far apart for alphas a step apart): how many differ, by how much at most, where first.
fn differences(a: &[u8], b: &[u8], width: i32) -> (usize, i32, (i32, i32)) {
    let (mut count, mut worst, mut at) = (0, 0, (-1, -1));
    let pre = |p: &[u8], c: usize| if c == 3 { p[3] as i32 } else { (p[c] as i32 * p[3] as i32 + 127) / 255 };
    for (i, (p, q)) in a.as_chunks::<4>().0.iter().zip(b.as_chunks::<4>().0).enumerate() {
        let d = (0..4).map(|c| (pre(p, c) - pre(q, c)).abs()).max().unwrap_or(0);
        if d > 0 {
            if count == 0 {
                at = ((i % width as usize) as i32, (i / width as usize) as i32);
            }
            count += 1;
            worst = worst.max(d);
        }
    }
    (count, worst, at)
}

fn rgba_at(b: &ImageBitmap, x: i32, y: i32) -> [u8; 4] {
    let p = b.pixels();
    let i = (y as usize * b.width() as usize + x as usize) * 4;
    [p[i], p[i + 1], p[i + 2], p[i + 3]]
}

/// What a watermark and frame tool draws over a photo, all of it across tiles' seams: a gradient, the photo scaled
/// (bilinear and, turned, cubic), a rounded frame, a path, a clip, and text and a circle in a layer at an alpha over
/// all of it (`exact`: only what the GPU works out the same whatever the target's size — paths' and glyphs'
/// coverage, layers, solid rects on whole pixels).
fn scene(c: &mut Canvas<'_>, photo: &ImageBitmap, w: f32, h: f32, exact: bool) {
    if exact {
        c.draw_rect(xywh(0.0, 0.0, w, h), &Paint { color: Color::new(0.1, 0.2, 0.5, 1.0), ..Paint::default() });
        c.draw_rect(
            xywh(100.0, 64.0, w - 300.0, 33.0),
            &Paint { color: Color::new(0.9, 0.6, 0.3, 0.7), ..Paint::default() },
        );
    } else {
        let sky = LinearGradientShader(
            Offset::Zero,
            Offset::new(w, h),
            &[Color::new(0.1, 0.2, 0.5, 1.0), Color::new(0.9, 0.6, 0.3, 1.0)],
            None,
            TileMode::Clamp,
        );
        c.draw_rect(xywh(0.0, 0.0, w, h), &Paint { shader: Some(sky), ..Paint::default() });
        let low = Paint { filter_quality: FilterQuality::Low, ..Paint::default() };
        let whole = IntSize::new(photo.width(), photo.height());
        c.draw_image_rect_with(photo, IntOffset::Zero, whole, IntOffset::new(60, 50), IntSize::new(833, 607), &low);
        c.with_save(|c| {
            c.rotate_about(11.0, w * 0.7, h * 0.7);
            let cubic = Paint { filter_quality: FilterQuality::High, ..Paint::default() };
            let (from, to) = (IntOffset::new(100, 80), IntOffset::new(600, 520));
            c.draw_image_rect_with(photo, from, IntSize::new(300, 200), to, IntSize::new(410, 270), &cubic);
        });
        let frame = Paint {
            color: Color::new(0.95, 0.95, 0.9, 0.85),
            style: PaintingStyle::Stroke,
            stroke_width: 23.5,
            ..Paint::default()
        };
        c.draw_round_rect(30.3, 25.7, w - 30.3, h - 25.7, 41.0, 41.0, &frame);
        c.with_save(|c| {
            c.clip_path(&oval(Rect::new(w * 0.55, h * 0.05, w * 0.95, h * 0.45)), ClipOp::Intersect);
            c.draw_rect(xywh(0.0, 0.0, w, h), &Paint { color: Color::new(0.2, 0.8, 0.4, 0.5), ..Paint::default() });
        });
    }
    let mut crossed = star(w * 0.3, h * 0.62, 210.0);
    crossed.fill_type = PathFillType::EvenOdd;
    c.draw_path(&crossed, &Paint { color: Color::new(0.9, 0.2, 0.3, 0.7), ..Paint::default() });
    // A watermark: text at an alpha, in a layer over all of it.
    let faded = Paint { color: Color::new(0.0, 0.0, 0.0, 0.6), ..Paint::default() };
    c.with_save_layer(xywh(0.0, 0.0, w, h), &faded, |c| {
        let white = Paint { color: Color::new(1.0, 1.0, 1.0, 0.5), ..Paint::default() };
        c.draw_circle(Offset::new(w * 0.5, h * 0.5), 180.5, &white);
        let words = text("KompozR watermark", Offset::new(w * 0.18, h * 0.52), Font::new(64.0));
        c.context().draw_text(&words, Color::new(1.0, 1.0, 1.0, 0.9));
    });
}

/// A bitmap bigger than a tile is drawn into tile by tile, each the drawing moved by its corner, and comes back as
/// one texture of all of it does: the same pixels where what is drawn is worked out the same whatever the target's
/// size (paths, text, layers, solid rects); elsewhere (a gradient, images, anti-aliased edges of rounded and turned
/// shapes — the GPU interpolating across a smaller target) within a step of 255, at a few pixels in a thousand, no
/// seam between tiles. Drawn into again, over what it holds; drawn onto a target from its tiles as one texture of it
/// is; and as a bitmap the renderer only reads back (Rgb565), and one of half floats (F16).
pub fn big_bitmaps_are_drawn_in_tiles_as_in_one(g: &mut Gpu) {
    let bitmaps = Bitmaps::new(g);
    let (w, h) = (1100, 900);
    let (wf, hf) = (w as f32, h as f32);
    let picture = photo(700, 500);
    check!(bitmaps.renderer.borrow().max_tile_size() >= 1100, "  {}", bitmaps.renderer.borrow().max_tile_size());
    let drawn = |tiles: i32, config: ImageBitmapConfig, exact: bool| {
        bitmaps.tiles(tiles);
        let b = ImageBitmap::new(w, h, config, true, &ColorSpaces::Srgb);
        scene(&mut Canvas::from_image(&b), &picture, wf, hf, exact);
        // Drawn into again, over what it holds.
        let band = Paint { color: Color::new(0.1, 0.1, 0.1, 0.5), ..Paint::default() };
        Canvas::from_image(&b).draw_rect(xywh(250.0, 300.0, 600.0, 17.0), &band);
        b.pixels();
        b
    };
    let argb = ImageBitmapConfig::Argb8888;
    for exact in [true, false] {
        let one = drawn(4096, argb, exact);
        // (Tiles of 256 and 300: 224 and 256 px cores, seams everywhere; 1024: a seam through the middle.)
        for size in [256, 300, 1024] {
            let tiled = drawn(size, argb, exact);
            let (count, worst, at) = differences(&one.pixels(), &tiled.pixels(), w);
            let what = if exact { "the exact scene" } else { "the whole scene" };
            let most = if exact { 0 } else { (w * h) as usize / 200 };
            check!(
                count <= most && worst <= 1,
                "  {what}, tiles of {size}: {count} pixels differ, by {worst} at most, first at {at:?}"
            );
        }
        if !exact {
            // Drawn onto a target from its tiles (bilinear, scaled down) as one texture of it is.
            let shown = |b: &ImageBitmap, tiles: i32| {
                bitmaps.tiles(tiles);
                let mut r = bitmaps.renderer.borrow_mut();
                render_by(
                    &mut r,
                    550,
                    450,
                    |ctx| {
                        let all = Rect::new(0.0, 0.0, wf, hf);
                        ctx.draw_image(b, all, Rect::new(0.0, 0.0, 550.0, 450.0), 1.0, FilterQuality::Low);
                    },
                    ClearColor::WHITE,
                )
            };
            let tiled = drawn(256, argb, false);
            let (a, b) = (shown(&one, 4096), shown(&tiled, 256));
            // (Within a step: each tile's texture sampled where one texture of all of it would be; how often its
            // filtering's weights round apart is the GPU's — SwiftShader's at a sixth of the pixels, lavapipe's at a
            // few in a thousand.)
            let (count, worst, at) = differences(&a.rgba, &b.rgba, 550);
            check!(worst <= 1, "  drawn from tiles: {count} differ, by {worst}, at {at:?}");
        }
    }
    // Rgb565 (read back into the bitmap as it is drawn) and F16 (kept in half floats) the same way.
    for config in [ImageBitmapConfig::Rgb565, ImageBitmapConfig::F16] {
        let (one, tiled) = (drawn(4096, config, true), drawn(300, config, true));
        let (count, worst, at) = differences(&one.pixels(), &tiled.pixels(), w);
        check!(count == 0, "  {config:?}, tiles of 300: {count} pixels differ, by {worst} at most, first at {at:?}");
        if config == ImageBitmapConfig::F16 {
            let (a, b) = (one.floats(), tiled.floats());
            let far = a.iter().zip(b.iter()).map(|(x, y)| (x - y).abs()).fold(0.0f32, f32::max);
            check!(a.len() == b.len() && far <= 1.0 / 1024.0, "  F16's floats: {far} apart at most");
        }
    }
    bitmaps.done();
}

/// A bitmap of a 50 MP photo and its frame (8192 x 7000: bigger than any tile, 229 MB of pixels) is drawn into, read
/// back whole (its far corners right), and drawn onto a target from its tiles; a picture as big is drawn offscreen
/// (`Renderer::render_picture`, what GraphicsLayer.toImageBitmap and a drag's image go through) the same way.
pub fn a_bitmap_bigger_than_a_texture_is_drawn_whole(g: &mut Gpu) {
    let bitmaps = Bitmaps::new(g);
    // (Smaller on the web: wasm32's 4 GB holds the bitmap, its tiles' readbacks and the test's copies with room.)
    let (w, h) = if cfg!(target_family = "wasm") { (5000, 2000) } else { (8192, 7000) };
    let (wf, hf) = (w as f32, h as f32);
    let tile = bitmaps.renderer.borrow().max_tile_size();
    check!(tile < w, "  tiles of {tile}");
    let corners = |c: &mut Canvas<'_>| {
        let square = |c: &mut Canvas<'_>, x: f32, y: f32, color: Color| {
            c.draw_rect(xywh(x, y, 64.0, 64.0), &Paint { color, ..Paint::default() });
        };
        c.draw_rect(xywh(0.0, 0.0, wf, hf), &Paint { color: Color::new(0.5, 0.5, 0.5, 1.0), ..Paint::default() });
        square(c, 0.0, 0.0, Color::new(1.0, 0.0, 0.0, 1.0));
        square(c, wf - 64.0, 0.0, Color::new(0.0, 1.0, 0.0, 1.0));
        square(c, 0.0, hf - 64.0, Color::new(0.0, 0.0, 1.0, 1.0));
        square(c, wf - 64.0, hf - 64.0, Color::new(1.0, 1.0, 0.0, 1.0));
        // A frame all around it, 40 px in, and a line across its tiles.
        let frame = Paint { color: Color::White, style: PaintingStyle::Stroke, stroke_width: 16.0, ..Paint::default() };
        c.draw_rect(xywh(40.0, 40.0, wf - 80.0, hf - 80.0), &frame);
        let line = Paint { color: Color::Black, stroke_width: 8.0, ..Paint::default() };
        c.draw_line(Offset::new(200.0, 300.0), Offset::new(wf - 200.0, hf - 300.0), &line);
    };
    let big = ImageBitmap::new(w, h, ImageBitmapConfig::Argb8888, true, &ColorSpaces::Srgb);
    corners(&mut Canvas::from_image(&big));
    let at = |b: &ImageBitmap, x: i32, y: i32| rgba_at(b, x, y);
    let check_corners = |b: &ImageBitmap, what: &str| {
        let want = [
            (2, 2, [255, 0, 0, 255]),
            (w - 3, 2, [0, 255, 0, 255]),
            (2, h - 3, [0, 0, 255, 255]),
            (w - 3, h - 3, [255, 255, 0, 255]),
            (w / 2, 20, [128, 128, 128, 255]),
            (w / 2, 44, [255, 255, 255, 255]),
            (w - 44, h / 3, [255, 255, 255, 255]),
        ];
        for (x, y, rgba) in want {
            let got = at(b, x, y);
            check!(got.iter().zip(rgba).all(|(&g, w)| (g as i32 - w).abs() <= 1), "  {what} at ({x}, {y}): {got:?}");
        }
        // (On the line across it, at a seam's far side.)
        let x = w * 3 / 4;
        let y = (300.0 + (x - 200) as f32 * (h - 600) as f32 / (w - 400) as f32).round() as i32;
        check!(at(b, x, y)[0] < 40, "  {what}: the line at ({x}, {y}): {:?}", at(b, x, y));
    };
    check!(big.pixels().len() == (w * h * 4) as usize);
    check_corners(&big, "drawn into");
    // Drawn onto a target from its tiles, scaled down.
    let shown = {
        let mut r = bitmaps.renderer.borrow_mut();
        render_by(
            &mut r,
            w / 8,
            h / 8,
            |ctx| {
                let dst = Rect::new(0.0, 0.0, wf / 8.0, hf / 8.0);
                ctx.draw_image(&big, Rect::new(0.0, 0.0, wf, hf), dst, 1.0, FilterQuality::Medium);
            },
            ClearColor::TRANSPARENT,
        )
    };
    let (sw, sh) = (w / 8, h / 8);
    check!(
        near(shown.at(1, 1), 255, 0, 0, 2)
            && near(shown.at(sw - 2, 1), 0, 255, 0, 2)
            && near(shown.at(1, sh - 2), 0, 0, 255, 2)
            && near(shown.at(sw - 2, sh - 2), 255, 255, 0, 2),
        "  drawn from its tiles: {:?} {:?} {:?} {:?}",
        shown.at(1, 1),
        shown.at(sw - 2, 1),
        shown.at(1, sh - 2),
        shown.at(sw - 2, sh - 2)
    );
    drop(big);
    // Offscreen, as big.
    let mut picture = Picture::new();
    corners(&mut Canvas::new(&mut picture, Offset::Zero));
    let got: Rc<RefCell<Option<Option<ImageBitmap>>>> = Rc::default();
    {
        let into = got.clone();
        let mut r = bitmaps.renderer.borrow_mut();
        r.device_mut().begin_frame();
        r.render_picture(w, h, &picture, Box::new(move |b| *into.borrow_mut() = Some(b)));
        r.device_mut().end_frame(false);
    }
    let rendered = got.borrow_mut().take().flatten();
    check!(rendered.as_ref().is_some_and(|b| b.pixels_current() && b.width() == w), "  render_picture's bitmap");
    if let Some(b) = &rendered {
        check_corners(b, "rendered offscreen");
    }
    bitmaps.done();
}
