//! Pictures in colors of their own (an ICC profile's: Display P3 here): drawn as sRGB where the target is, past 0..1 on
//! a target of half floats, against a model worked out from CSS Color 4's matrix; the same from tiles, as a paint, and
//! drawn into. And pictures with gain maps (Ultra HDR) against the specification's formula.

use crate::harness::Gpu;
use crate::scenes::xywh;
use kompoz_gpu::device::{ClearColor, Format, IRect, TextureUsage};
use kompoz_gpu::renderer::RendererBitmaps;
use kompoz_gpu::{HdrEncoding, Renderer, VideoTarget};
use kompoz_graphics::{BlurEffect, FilterQuality, Gainmap, GainmapPrimaries, ImageBitmap, ImageColors, Rect, TileMode};
use kompoz_ui::draw::{BitmapRenderer, Canvas, Paint, set_bitmap_renderer};
use kompoz_ui::graphics_context::{CornerRadii, GraphicsContext, LayerTransform};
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
    pixels.iter().map(|p| std::array::from_fn(|i| half(u16::from_ne_bytes([p[2 * i], p[2 * i + 1]])))).collect()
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

/// `c` (Display P3) through a gain of `g` (0..1) by the gain map's formula, on a display showing `headroom` times SDR
/// white.
fn gained(c: [u8; 4], g: f64, map: &Gainmap, headroom: f64) -> [f64; 3] {
    let (low, high) = (map.min_display_ratio_for_hdr_transition as f64, map.display_ratio_for_full_hdr as f64);
    let weight = ((headroom.log2() - low.log2()) / (high.log2() - low.log2())).clamp(0.0, 1.0);
    let light: [f64; 3] = std::array::from_fn(|i| {
        let recovery = g.powf(1.0 / map.gamma[i] as f64);
        let (min, max) = ((map.ratio_min[i] as f64).log2(), (map.ratio_max[i] as f64).log2());
        let gain = ((min * (1.0 - recovery) + max * recovery) * weight).exp2();
        (srgb_decode(c[i] as f64 / 255.0) + map.epsilon_sdr[i] as f64) * gain - map.epsilon_hdr[i] as f64
    });
    p3_to_srgb(light).map(|v| srgb_encode(v.min(headroom)))
}

/// An HDR display showing `headroom` times SDR white.
fn hdr(headroom: f32) -> VideoTarget {
    VideoTarget { hdr: true, sdr_white_nits: 203.0, peak_nits: 203.0 * headroom, headroom, wide_gamut: false }
}

pub fn gain_maps_brighten_pictures_as_the_display_shows(g: &mut Gpu) {
    let colors = [[255, 255, 255, 255], [200, 100, 50, 255], [128, 128, 128, 255], [0, 0, 0, 255]];
    let gains = [255u8, 200, 90, 0];
    let image = ImageBitmap::from_pixels_in(4, 1, colors.concat(), Some(ImageColors::display_p3())).expect("a picture");
    let plain = ImageBitmap::from_pixels_in(4, 1, colors.concat(), image.colors()).expect("a picture");
    let contents = gains.iter().flat_map(|&v| [v, v, v, 255]).collect();
    let map = Gainmap {
        ratio_min: [0.5, 1.0, 1.0],
        ratio_max: [8.0, 6.0, 4.0],
        gamma: [1.0, 2.0, 0.5],
        epsilon_sdr: [1.0 / 64.0; 3],
        epsilon_hdr: [1.0 / 64.0, 1.0 / 32.0, 0.0],
        display_ratio_for_full_hdr: 8.0,
        ..Gainmap::new(ImageBitmap::from_pixels(4, 1, contents).expect("a map"))
    };
    image.set_gainmap(Some(map.clone()));
    let all = Rect::new(0.0, 0.0, 4.0, 1.0);
    let draw = |g: &mut Gpu, image: &ImageBitmap, target, quality| {
        draw_floats(&mut g.renderer, 4, 1, target, |c| c.draw_image(image, all, all, 1.0, quality))
    };
    for headroom in [1.5, 3.0, 8.0, 20.0] {
        for quality in [FilterQuality::None, FilterQuality::Medium] {
            let got = draw(g, &image, hdr(headroom), quality);
            for (i, p) in got.iter().enumerate() {
                let want = gained(colors[i], gains[i] as f64 / 255.0, &map, headroom as f64);
                let near = (0..3).all(|k| (p[k] as f64 - want[k]).abs() < 0.006 * want[k].abs().max(1.0));
                check!(near, "  at {headroom}, {quality:?}, pixel {i}: {p:?}, want {want:?}");
            }
        }
    }
    // The SDR picture: an SDR window, an HDR display with no room now, 8 bits.
    for target in [VideoTarget::default(), hdr(1.0)] {
        let (a, b) = (draw(g, &image, target, FilterQuality::None), draw(g, &plain, target, FilterQuality::None));
        check!(a == b, "  for {target:?}: {a:?}, want {b:?}");
    }
    let [a, b] = [&image, &plain]
        .map(|i| g.render_cleared(4, 1, BLACK, |c| c.draw_image(i, all, all, 1.0, FilterQuality::None)));
    check!(a.rgba == b.rgba, "  in 8 bits: not the SDR picture");
    // Gains for other primaries than the picture's: worked out in those (here sRGB's, all it has).
    let srgb = ImageBitmap::from_pixels(4, 1, colors.concat()).expect("a picture");
    let spaces = kompoz_graphics::colorspace::ColorSpaces::DisplayP3.clone();
    let flat = Gainmap { ratio_min: [2.0; 3], ..Gainmap::new(map.gainmap_contents.clone()) };
    let mut drawn = Vec::new();
    for primaries in [None, Some(GainmapPrimaries(std::sync::Arc::new(spaces)))] {
        srgb.set_gainmap(Some(Gainmap { alternative_image_primaries: primaries, ..flat.clone() }));
        drawn.push(draw(g, &srgb, hdr(8.0), FilterQuality::None));
    }
    // (the same gain on each channel: the same in any primaries)
    let near = drawn[0].iter().zip(&drawn[1]).all(|(a, b)| (0..3).all(|i| (a[i] - b[i]).abs() < 4e-3));
    check!(near && drawn[0][0][0] > 1.3, "  in other primaries: {drawn:?}");
    g.renderer.set_video_target(VideoTarget::default());
}

pub fn gain_maps_follow_crops_tiles_layers_and_effects(g: &mut Gpu) {
    let (w, h) = (150, 90);
    let rgba = (0..w * h).flat_map(|i| [100 + (i % w) as u8, 120, 200, 255]).collect();
    let image = ImageBitmap::from_pixels(w, h, rgba).expect("a picture");
    let gains = (0..15 * 9).flat_map(|i| [(i % 15 * 17) as u8, (i / 15 * 28) as u8, 128, 255]).collect();
    let contents = ImageBitmap::from_pixels(15, 9, gains).expect("a map");
    image.set_gainmap(Some(Gainmap { ratio_max: [4.0; 3], ..Gainmap::new(contents) }));
    let all = Rect::new(0.0, 0.0, w as f32, h as f32);
    let quality = FilterQuality::Low;
    let whole = draw_floats(&mut g.renderer, w, h, hdr(4.0), |c| c.draw_image(&image, all, all, 1.0, quality));
    let worst = |a: &[[f32; 4]], b: &[[f32; 4]]| {
        a.as_flattened().iter().zip(b.as_flattened()).map(|(a, b)| (a - b).abs()).fold(0.0, f32::max)
    };
    check!(whole.as_flattened().iter().any(|&v| v > 1.4), "  nothing past SDR white");
    // A part of it, where it is in the whole.
    let part = xywh(40.0, 20.0, 60.0, 50.0);
    let cut = draw_floats(&mut g.renderer, 60, 50, hdr(4.0), |c| {
        c.draw_image(&image, part, xywh(0.0, 0.0, 60.0, 50.0), 1.0, quality)
    });
    let same: Vec<[f32; 4]> = (0..60 * 50).map(|i| whole[(20 + i / 60) * w as usize + 40 + i % 60]).collect();
    check!(worst(&cut, &same) < 4e-3, "  cropped: off by {}", worst(&cut, &same));
    g.renderer.set_max_tile_size(64);
    let tiled = draw_floats(&mut g.renderer, w, h, hdr(4.0), |c| c.draw_image(&image, all, all, 1.0, quality));
    g.renderer.set_max_tile_size(i32::MAX);
    check!(worst(&tiled, &whole) < 4e-3, "  from tiles: off by {}", worst(&tiled, &whole));
    // In a layer, and through an effect's passes (a blur of a flat bright picture: as bright in its middle).
    let layered = draw_floats(&mut g.renderer, w, h, hdr(4.0), |c| {
        c.push_layer(all, CornerRadii::Zero, 1.0, LayerTransform::Identity);
        c.draw_image(&image, all, all, 1.0, quality);
        c.pop_layer();
    });
    check!(worst(&layered, &whole) < 4e-3, "  in a layer: off by {}", worst(&layered, &whole));
    let white = ImageBitmap::from_pixels(w, h, vec![255; (w * h * 4) as usize]).expect("a picture");
    white.set_gainmap(Some(Gainmap::new(white.clone())));
    let blur = BlurEffect(4.0, 4.0, TileMode::Clamp);
    let blurred = draw_floats(&mut g.renderer, w, h, hdr(4.0), |c| {
        c.push_effect_layer(all, &blur, 1.0);
        c.draw_image(&white, all, all, 1.0, quality);
        c.pop_layer();
    });
    let (middle, want) = (blurred[(45 * w + 75) as usize][0], srgb_encode(2.0) as f32);
    check!((middle - want).abs() < 0.01, "  blurred: {middle}, want {want}");
    white.set_gainmap(None); // (it holds itself)
    g.renderer.set_video_target(VideoTarget::default());
}

const WIDE: VideoTarget =
    VideoTarget { hdr: false, sdr_white_nits: 203.0, peak_nits: 203.0, headroom: 1.0, wide_gamut: true };

/// `draw` on a wide-gamut window's frame cleared with `clear`, as its Display P3 swapchain gets it.
fn shown_in_p3(
    r: &mut Renderer,
    (w, h): (i32, i32),
    clear: ClearColor,
    draw: impl FnOnce(&mut Renderer),
) -> Vec<[u8; 4]> {
    r.set_video_target(WIDE);
    r.device_mut().begin_frame();
    let usage = TextureUsage::SAMPLED | TextureUsage::RENDER_TARGET;
    let frame = r.device_mut().create_texture(w, h, Format::Rgba16f, usage).expect("a frame");
    let window = r.device_mut().create_texture(w, h, Format::Rgba8, usage).expect("a window");
    r.begin_target(frame.id(), Some(clear));
    draw(r);
    r.end_target();
    r.present_hdr(frame.id(), window.id(), 0, HdrEncoding::DisplayP3);
    r.flush();
    let pixels = r.device_mut().read_pixels(window.id(), IRect::new(0, 0, w, h));
    r.device_mut().end_frame(false);
    r.end_frame();
    r.set_video_target(VideoTarget::default());
    pixels.as_chunks::<4>().0.to_vec()
}

/// An sRGB pixel (premultiplied, 8 bits) as Display P3's (CSS Color 4's matrix).
fn srgb_in_p3(p: [u8; 4]) -> [f64; 3] {
    let a = if p[3] == 0 { 255.0 } else { p[3] as f64 };
    let l = [p[0], p[1], p[2]].map(|v| srgb_decode(v as f64 / a));
    let m = [
        [0.8224619687, 0.1775380313, 0.0],
        [0.0331941989, 0.9668058011, 0.0],
        [0.0170826307, 0.0723974407, 0.9105199286],
    ];
    m.map(|r| srgb_encode((r[0] * l[0] + r[1] * l[1] + r[2] * l[2]).clamp(0.0, 1.0)) * a)
}

/// A wide-gamut window: a Display P3 picture's own bytes reach the display, in a layer too; sRGB content, blended and
/// translucent, is the same color as in an sRGB window; a gain map isn't applied.
pub fn wide_gamut_windows_show_display_p3_and_the_same_srgb(g: &mut Gpu) {
    let (w, h) = (COLORS.len() as i32, 1);
    let p3 = picture(w, h);
    let all = Rect::new(0.0, 0.0, w as f32, h as f32);
    let map = ImageBitmap::from_pixels(1, 1, vec![255; 4]).expect("a map");
    p3.set_gainmap(Some(Gainmap::new(map)));
    for layer in [false, true] {
        let got = shown_in_p3(&mut g.renderer, (w, h), BLACK, |c| {
            if layer {
                c.push_layer(all, CornerRadii::Zero, 1.0, LayerTransform::Identity);
            }
            c.draw_image(&p3, all, all, 1.0, FilterQuality::None);
            if layer {
                c.pop_layer();
            }
        });
        for (c, p) in COLORS.into_iter().zip(&got).filter(|(c, _)| c[3] == 255) {
            check!((0..3).all(|i| p[i].abs_diff(c[i]) <= 1), "  layer {layer}: {c:?} shown as {p:?}");
        }
    }
    // Every gray, and colors, under a translucent picture and at half alpha on a window that is itself transparent.
    let (w, h) = (256, 4);
    let colors = |i: i32| match i / w {
        0 => [(i % w) as u8; 3],
        1 => [(i % w) as u8, 0, 0],
        2 => [30, (i % w) as u8, 200],
        _ => [255, 255 - (i % w) as u8, 0],
    };
    let rgba = |alpha: u8| (0..w * h).flat_map(|i| colors(i).into_iter().chain([alpha])).collect();
    let opaque = ImageBitmap::from_pixels(w, h, rgba(255)).expect("a picture");
    let glass = ImageBitmap::from_pixels(w, h, [20, 120, 220, 100].repeat((w * h) as usize)).expect("a picture");
    let half = ImageBitmap::from_pixels(w, h, rgba(128)).expect("a picture");
    let all = Rect::new(0.0, 0.0, w as f32, h as f32);
    for (what, clear, images, allowed) in [
        ("opaque", BLACK, vec![&opaque], 1.0),
        ("blended", BLACK, vec![&opaque, &glass], 2.0),
        ("translucent", ClearColor::TRANSPARENT, vec![&half], 3.0),
    ] {
        let draw = |c: &mut Renderer| images.iter().for_each(|i| c.draw_image(i, all, all, 1.0, FilterQuality::None));
        let srgb = g.render_cleared(w, h, clear, draw);
        let shown = shown_in_p3(&mut g.renderer, (w, h), clear, draw);
        let mut worst = 0.0f64;
        for (i, p) in shown.iter().enumerate() {
            let s = srgb.at(i as i32 % w, i as i32 / w);
            let want = srgb_in_p3(s);
            worst = (0..3).map(|c| (p[c] as f64 - want[c]).abs()).fold(worst, f64::max);
            if what == "opaque" && i < 256 {
                check!(*p == s, "  gray {i}: {p:?}, in sRGB {s:?}");
            }
        }
        check!(worst <= allowed, "  {what}: off by {worst}");
    }
}

/// A half float's value.
fn half(h: u16) -> f32 {
    let (e, m) = ((h >> 10) & 0x1f, (h & 0x3ff) as f32);
    let v = match e {
        0 => m * 2f32.powi(-24),
        31 => f32::INFINITY,
        _ => (m + 1024.0) * 2f32.powi(e as i32 - 25),
    };
    if h & 0x8000 != 0 { -v } else { v }
}
