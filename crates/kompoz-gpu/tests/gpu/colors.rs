//! Pictures in colors of their own (an ICC profile's: Display P3 here): drawn as sRGB where the target is, past 0..1 on
//! a target of half floats, against a model worked out from CSS Color 4's matrix; the same from tiles, as a paint, and
//! drawn into.

use crate::harness::Gpu;
use crate::scenes::xywh;
use kompoz_gpu::device::{ClearColor, Format, IRect, TextureUsage};
use kompoz_gpu::renderer::RendererBitmaps;
use kompoz_gpu::{Renderer, VideoTarget};
use kompoz_graphics::{FilterQuality, ImageBitmap, ImageColors, Rect, TileMode};
use kompoz_ui::draw::{BitmapRenderer, Canvas, Paint, set_bitmap_renderer};
use kompoz_ui::graphics_context::GraphicsContext;
use std::cell::RefCell;
use std::rc::Rc;

const BLACK: ClearColor = ClearColor::new(0.0, 0.0, 0.0, 1.0);

pub fn srgb_decode(v: f64) -> f64 {
    if v <= 0.04045 { v / 12.92 } else { ((v + 0.055) / 1.055).powf(2.4) }
}

pub fn srgb_encode(v: f64) -> f64 {
    let a = v.abs();
    let e = if a <= 0.0031308 { a * 12.92 } else { 1.055 * a.powf(1.0 / 2.4) - 0.055 };
    if v < 0.0 { -e } else { e }
}

/// Display P3's linear light as sRGB's (CSS Color 4).
pub fn p3_to_srgb(c: [f64; 3]) -> [f64; 3] {
    let m = [
        [1.2249401763, -0.2249401763, 0.0],
        [-0.0420569547, 1.0420569547, 0.0],
        [-0.0196375546, -0.0786360456, 1.0982736001],
    ];
    m.map(|r| r[0] * c[0] + r[1] * c[1] + r[2] * c[2])
}

/// `draw` on a target of half floats cleared black, for `target`, read back (RGBA).
pub fn draw_floats(
    r: &mut Renderer,
    w: i32,
    h: i32,
    target: VideoTarget,
    draw: impl FnOnce(&mut Renderer),
) -> Vec<[f32; 4]> {
    r.set_video_target(target);
    r.device_mut().begin_frame();
    let usage = TextureUsage::SAMPLED | TextureUsage::RENDER_TARGET;
    let out = r.device_mut().create_texture(w, h, Format::Rgba16f, usage).expect("a target");
    r.begin_target(out.id(), Some(BLACK));
    draw(r);
    r.end_target();
    r.flush();
    let halves = r.device_mut().read_pixels(out.id(), IRect::new(0, 0, w, h));
    r.device_mut().end_frame(false);
    r.end_frame();
    r.set_video_target(VideoTarget::default());
    let pixels = halves.as_chunks::<8>().0;
    pixels
        .iter()
        .map(|p| std::array::from_fn(|i| crate::video::half(u16::from_ne_bytes([p[2 * i], p[2 * i + 1]]))))
        .collect()
}

const COLORS: [[u8; 4]; 6] = [
    [255, 0, 0, 255],
    [0, 255, 0, 255],
    [200, 100, 50, 255],
    [128, 128, 128, 255],
    [200, 100, 50, 128],
    [9, 3, 250, 0],
];

/// `w` x `h` of COLORS, one a pixel, in Display P3.
fn picture(w: i32, h: i32) -> ImageBitmap {
    let rgba = (0..w * h).flat_map(|i| COLORS[(i % w + i / w) as usize % COLORS.len()]).collect();
    ImageBitmap::from_pixels_in(w, h, rgba, Some(ImageColors::display_p3())).expect("a picture")
}

/// What of it shows over black, unclipped.
fn model(c: [u8; 4]) -> [f64; 3] {
    let light = p3_to_srgb([c[0], c[1], c[2]].map(|v| srgb_decode(v as f64 / 255.0)));
    light.map(srgb_encode)
}

pub fn pictures_are_drawn_in_their_own_colors(g: &mut Gpu) {
    let (w, h) = (COLORS.len() as i32, 1);
    let image = picture(w, h);
    let src = Rect::new(0.0, 0.0, w as f32, h as f32);
    let dst = xywh(0.0, 0.0, w as f32, h as f32);
    for quality in [FilterQuality::None, FilterQuality::Low, FilterQuality::Medium] {
        let got = g.render_cleared(w, h, BLACK, |c| c.draw_image(&image, src, dst, 1.0, quality));
        for (x, c) in COLORS.into_iter().enumerate() {
            let want = model(c).map(|v| v.clamp(0.0, 1.0) * c[3] as f64);
            let p = got.at(x as i32, 0);
            let worst = (0..3).map(|i| (p[i] as f64 - want[i]).abs()).fold(0.0, f64::max);
            // (a premultiplied texel's rounding, at half alpha)
            check!(worst <= if c[3] == 255 { 1.0 } else { 2.0 }, "  {quality:?} {c:?}: {p:?}, want {want:?}");
        }
    }
    // Past sRGB on half floats, whether the window's HDR or not.
    let got = draw_floats(&mut g.renderer, w, h, VideoTarget::default(), |c| {
        c.draw_image(&image, src, dst, 1.0, FilterQuality::None)
    });
    for (p, c) in got.iter().zip(COLORS).filter(|(_, c)| c[3] == 255) {
        let want = model(c);
        check!((0..3).all(|i| (p[i] as f64 - want[i]).abs() < 4e-3), "  {c:?}: {p:?}, want {want:?}");
    }
    check!(got[0][0] > 1.05 && got[0][1] < -0.1, "  red clipped: {:?}", got[0]);
}

pub fn pictures_in_their_own_colors_tile_paint_and_are_drawn_into(g: &mut Gpu) {
    let (w, h) = (150, 90);
    let image = picture(w, h);
    let src = Rect::new(0.0, 0.0, w as f32, h as f32);
    let dst = xywh(0.0, 0.0, w as f32, h as f32);
    let one = g.render_cleared(w, h, BLACK, |c| c.draw_image(&image, src, dst, 1.0, FilterQuality::None));
    g.renderer.set_max_tile_size(64);
    let tiled = g.render_cleared(w, h, BLACK, |c| c.draw_image(&image, src, dst, 1.0, FilterQuality::None));
    g.renderer.set_max_tile_size(i32::MAX);
    check!(one.rgba == tiled.rgba, "  from tiles: not what one texture draws");
    // A paint: in sRGB (converted on the CPU, to 8 bits).
    let shader = kompoz_graphics::ImageShader(image.clone(), TileMode::Clamp, TileMode::Clamp);
    let painted = g.render_cleared(w, h, BLACK, |c| {
        Canvas::new(c, kompoz_graphics::Offset::Zero)
            .draw_rect(dst, &Paint { shader: Some(shader), ..Paint::default() })
    });
    let worst = one.rgba.iter().zip(&painted.rgba).map(|(a, b)| a.abs_diff(*b)).max();
    check!(worst <= Some(2), "  as a paint: off by {worst:?}");
    // Drawn into: what it held is sRGB now, under what is drawn.
    let renderer = Rc::new(RefCell::new(Renderer::new(Box::new(g.device.clone())).expect("a renderer")));
    set_bitmap_renderer(Some(RendererBitmaps::new(&renderer) as Rc<dyn BitmapRenderer>));
    let before = image.pixels();
    Canvas::from_image(&image).draw_rect(xywh(0.0, 0.0, 10.0, 10.0), &Paint::default());
    let after = image.pixels();
    set_bitmap_renderer(None);
    check!(image.colors().is_none() && after[..4] == [0, 0, 0, 255]);
    let rest = 4 * (w as usize * 10);
    // (what is transparent has no color once drawn)
    let near = |(a, b): (&[u8; 4], &[u8; 4])| a[3] == b[3] && (a[3] == 0 || (0..3).all(|i| a[i].abs_diff(b[i]) <= 2));
    check!(before[rest..].as_chunks().0.iter().zip(after[rest..].as_chunks().0).all(near), "  what it held changed");
    let mut r = renderer.borrow_mut();
    r.device_mut().begin_frame();
    r.end_frame();
    r.device_mut().end_frame(false);
}
