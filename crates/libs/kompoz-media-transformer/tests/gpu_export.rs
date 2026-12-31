//! An export's pictures drawn on the GPU as the export draws them (a renderer of its own drawing into a texture, read
//! back, made NV12 or P010): a decoded frame's colours kept, effects' geometry, look and overlays applied, HDR kept.
//! (Stage 20) A composition player's picture: drawn smaller, as RGBA. Skipped where the system has no GPU device
//! (lavapipe counts) unless `KOMPOZ_GPU_REQUIRED` is set. The pictures are written to `target/one-transformer/`
//! (before.png, after.png).

use kompoz_graphics::{Rect, UnitExt};
use kompoz_media_effect::{
    Affine, HslAdjustment, OverlayEffect, Presentation, SingleColorLut, StaticOverlaySettings, TextOverlay,
    TextureOverlay, VideoEffects,
};
use kompoz_media_engine::export::YuvLayout;
use kompoz_media_transformer::LayerPlacement;
use kompoz_media_transformer::gpu::GpuFrames;
use kompoz_media_transformer::pipeline::{Layer, Picture};
use kompoz_text::TextStyle;
use kompoz_video::{
    ColorPrimaries, ColorTransfer, GpuVideoFrame, LookHdr, PlaneLayout, VideoColor, VideoPixelFormat, YCbCrMatrix,
};
use std::sync::Arc;

/// The renderer for `w` × `h` pictures, none (the test skipped) where no device can be made and none is required.
fn frames(w: i32, h: i32, hdr: Option<ColorTransfer>) -> Option<GpuFrames> {
    match GpuFrames::new(w, h, hdr) {
        Ok(f) => Some(f),
        Err(e) if std::env::var_os("KOMPOZ_GPU_REQUIRED").is_none() => {
            eprintln!("skipped: no GPU device ({e})");
            None
        }
        Err(e) => panic!("no GPU device: {e}"),
    }
}

/// A 64 × 36 BT.709 frame: its left half red (Y 63, Cb 102, Cr 240), its right half grey (Y 126).
fn sdr_frame() -> GpuVideoFrame {
    let (w, h) = (64usize, 36usize);
    let (cw, ch) = (w / 2, h / 2);
    let mut data = Vec::new();
    for _ in 0..h {
        data.extend((0..w).map(|x| if x < w / 2 { 63u8 } else { 126 }));
    }
    for (red, grey) in [(102u8, 128u8), (240, 128)] {
        for _ in 0..ch {
            data.extend((0..cw).map(|x| if x < cw / 2 { red } else { grey }));
        }
    }
    let planes = vec![
        PlaneLayout { offset: 0, stride: w },
        PlaneLayout { offset: w * h, stride: cw },
        PlaneLayout { offset: w * h + cw * ch, stride: cw },
    ];
    GpuVideoFrame::from_planes(w as i32, h as i32, VideoPixelFormat::I420, VideoColor::BT709, data, planes)
}

/// The NV12 picture's pixel as BT.709 limited-range codes (Y, Cb, Cr).
fn nv12_at(yuv: &[u8], layout: &YuvLayout, x: usize, y: usize) -> (i32, i32, i32) {
    let c = layout.stride * layout.slice_height + (y / 2) * layout.stride + (x / 2) * 2;
    (yuv[y * layout.stride + x] as i32, yuv[c] as i32, yuv[c + 1] as i32)
}

/// The NV12 picture as RGBA (BT.709 limited range), for a PNG.
fn nv12_to_rgba(yuv: &[u8], layout: &YuvLayout) -> Vec<u8> {
    let mut out = Vec::new();
    for y in 0..layout.height as usize {
        for x in 0..layout.width as usize {
            let (l, cb, cr) = nv12_at(yuv, layout, x, y);
            let l = (l as f32 - 16.0) / 219.0;
            let (cb, cr) = ((cb as f32 - 128.0) / 224.0, (cr as f32 - 128.0) / 224.0);
            let r = l + 1.5748 * cr;
            let g = l - 0.1873 * cb - 0.4681 * cr;
            let b = l + 1.8556 * cb;
            out.extend([r, g, b].map(|v| (v.clamp(0.0, 1.0) * 255.0).round() as u8));
            out.push(255);
        }
    }
    out
}

fn save(name: &str, rgba: &[u8], w: i32, h: i32) {
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../target/one-transformer");
    let _ = std::fs::create_dir_all(&dir);
    if let Some(png) = kompoz_graphics::image::encode_png(w, h, rgba) {
        let _ = std::fs::write(dir.join(name), png);
    }
}

fn near(got: (i32, i32, i32), want: (i32, i32, i32), by: i32) -> bool {
    (got.0 - want.0).abs() <= by && (got.1 - want.1).abs() <= by && (got.2 - want.2).abs() <= by
}

#[test]
fn sdr_frames_keep_their_colours_and_take_the_effects() {
    // Before: no effects, the frame as it is.
    let Some(mut gpu) = frames(64, 36, None) else { return };
    let layout = YuvLayout::packed(64, 36, false);
    let none = VideoEffects::default();
    let before = gpu.render_frame(sdr_frame(), &none, None, 0, &layout).expect("a picture");
    save("before.png", &nv12_to_rgba(&before, &layout), 64, 36);
    let red = nv12_at(&before, &layout, 8, 18);
    let grey = nv12_at(&before, &layout, 56, 18);
    assert!(near(red, (63, 102, 240), 4), "red {red:?}");
    assert!(near(grey, (126, 128, 128), 3), "grey {grey:?}");

    // After: 72 high (128 × 72), no saturation, a caption over its bottom.
    let caption = TextOverlay::create_static_text_overlay(
        "KompozR",
        StaticOverlaySettings::Builder().set_background_frame_anchor(0.0, -0.6).build(),
    )
    .with_style(TextStyle { font_size: 20.sp(), ..TextStyle::default() });
    let effects = VideoEffects::new(vec![
        Presentation::create_for_height(72).into(),
        HslAdjustment::Builder().adjust_saturation(-100.0).build().into(),
        OverlayEffect::new(vec![TextureOverlay::from(caption)]).into(),
    ]);
    let look = effects.look(LookHdr::KeepHdr);
    assert!(look.is_some());
    let Some(mut gpu) = frames(128, 72, None) else { return };
    let layout = YuvLayout::packed(128, 72, false);
    let after = gpu.render_frame(sdr_frame(), &effects, look.as_ref(), 0, &layout).expect("a picture");
    save("after.png", &nv12_to_rgba(&after, &layout), 128, 72);
    // The red half grey now (its chroma neutral), at the scaled place.
    let was_red = nv12_at(&after, &layout, 16, 20);
    assert!((was_red.1 - 128).abs() <= 3 && (was_red.2 - 128).abs() <= 3, "{was_red:?}");
    assert!(was_red.0 > 40 && was_red.0 < 200, "{was_red:?}");
    // Some of the caption's pixels near the bottom middle (white text: bright luma).
    let bright =
        (52..62).flat_map(|y| (30..98).map(move |x| (x, y))).any(|(x, y)| nv12_at(&after, &layout, x, y).0 > 200);
    assert!(bright, "no caption drawn");
}

#[test]
fn hdr_frames_stay_hdr() {
    // A P010 PQ frame of SDR white (203 cd/m², PQ 0.58: code 572) and 1000 cd/m² (0.7518: 723).
    let (w, h) = (32usize, 16usize);
    let mut data = Vec::new();
    for _ in 0..h {
        for x in 0..w {
            let code: u16 = if x < w / 2 { 572 } else { 723 };
            data.extend_from_slice(&(code << 6).to_le_bytes());
        }
    }
    for _ in 0..h / 2 {
        for _ in 0..w / 2 {
            data.extend_from_slice(&(512u16 << 6).to_le_bytes());
            data.extend_from_slice(&(512u16 << 6).to_le_bytes());
        }
    }
    let color = VideoColor {
        matrix: YCbCrMatrix::Bt2020,
        transfer: ColorTransfer::Pq,
        primaries: ColorPrimaries::Bt2020,
        ..VideoColor::BT709
    };
    let planes = vec![PlaneLayout { offset: 0, stride: w * 2 }, PlaneLayout { offset: w * h * 2, stride: w * 2 }];
    let frame =
        || GpuVideoFrame::from_planes(w as i32, h as i32, VideoPixelFormat::P010, color, data.clone(), planes.clone());
    let Some(mut gpu) = frames(32, 16, Some(ColorTransfer::Pq)) else { return };
    let layout = YuvLayout::packed(32, 16, true);
    let out = gpu.render_frame(frame(), &VideoEffects::default(), None, 0, &layout).expect("a picture");
    let code = |x: usize| u16::from_le_bytes([out[x * 2 + 8 * layout.stride], out[x * 2 + 1 + 8 * layout.stride]]) >> 6;
    assert!((code(4) as i32 - 572).abs() <= 8, "SDR white: {}", code(4));
    assert!((code(28) as i32 - 723).abs() <= 8, "1000 cd/m²: {}", code(28));
    // (stage 20) Composited, then through the composition's geometry (made 32 high: the composited picture read
    // back as P010 and drawn again): still HDR, the same codes.
    let Some(mut gpu) = frames(64, 32, Some(ColorTransfer::Pq)) else { return };
    let layers = [Layer {
        frame: Arc::new(frame()),
        effects: VideoEffects::default(),
        look: None,
        placement: LayerPlacement { transform: Affine::IDENTITY, clip: None, alpha: 1.0 },
        black: 0.0,
    }];
    let effects = VideoEffects::new(vec![Presentation::create_for_height(32).into()]);
    let layout = YuvLayout::packed(64, 32, true);
    let picture = Picture { size: (32, 16), layers: &layers, effects: &effects, look: None, t_us: 0, scale: 1.0 };
    let out = gpu.render(&picture, &layout).expect("a picture");
    let code =
        |x: usize| u16::from_le_bytes([out[x * 2 + 16 * layout.stride], out[x * 2 + 1 + 16 * layout.stride]]) >> 6;
    assert!((code(8) as i32 - 572).abs() <= 10, "SDR white composited: {}", code(8));
    assert!((code(56) as i32 - 723).abs() <= 10, "1000 cd/m² composited: {}", code(56));
    // Tone mapped to SDR instead: an 8-bit picture whose white is (near) the top.
    let Some(mut gpu) = frames(32, 16, None) else { return };
    let look = kompoz_video::VideoLook { lut: None, hdr: LookHdr::ToneMapToSdr };
    let layout = YuvLayout::packed(32, 16, false);
    let sdr = gpu.render_frame(frame(), &VideoEffects::default(), Some(&look), 0, &layout).expect("a picture");
    let (white, bright) = (nv12_at(&sdr, &layout, 4, 8).0, nv12_at(&sdr, &layout, 28, 8).0);
    assert!(white > 150 && bright >= white, "{white} {bright}");
}

/// (stage 20) A `w` × `h` BT.709 frame of one colour (Y, Cb, Cr codes).
fn solid(w: usize, h: usize, (y, cb, cr): (i32, i32, i32)) -> Arc<GpuVideoFrame> {
    let (cw, ch) = (w / 2, h / 2);
    let mut data = vec![y as u8; w * h];
    data.extend(std::iter::repeat_n(cb as u8, cw * ch));
    data.extend(std::iter::repeat_n(cr as u8, cw * ch));
    let planes = vec![
        PlaneLayout { offset: 0, stride: w },
        PlaneLayout { offset: w * h, stride: cw },
        PlaneLayout { offset: w * h + cw * ch, stride: cw },
    ];
    Arc::new(GpuVideoFrame::from_planes(w as i32, h as i32, VideoPixelFormat::I420, VideoColor::BT709, data, planes))
}

const RED: (i32, i32, i32) = (63, 102, 240);
const GREY: (i32, i32, i32) = (126, 128, 128);
const BLACK: (i32, i32, i32) = (16, 128, 128);

/// (stage 20) A layer of `frame` through `effects`, at `transform`, clipped to `clip`, its alpha and black.
fn layer(
    frame: Arc<GpuVideoFrame>,
    effects: &VideoEffects,
    transform: Affine,
    clip: Option<Rect>,
    alpha: f32,
    black: f32,
) -> Layer {
    let placement = LayerPlacement { transform, clip, alpha };
    Layer { frame, effects: effects.clone(), look: effects.look(LookHdr::KeepHdr), placement, black }
}

/// (stage 20) `layers` composited into 64 × 36 (no composition effects), as NV12, saved as `name`.
fn composite(gpu: &mut GpuFrames, layers: &[Layer], name: &str) -> (Vec<u8>, YuvLayout) {
    let layout = YuvLayout::packed(64, 36, false);
    let none = VideoEffects::default();
    let picture = Picture { size: (64, 36), layers, effects: &none, look: None, t_us: 0, scale: 1.0 };
    let yuv = gpu.render(&picture, &layout).expect("a picture");
    save(name, &nv12_to_rgba(&yuv, &layout), 64, 36);
    (yuv, layout)
}

#[test]
fn layers_are_composited_in_their_places_faded_through_alpha_and_black_and_clipped() {
    let Some(mut gpu) = frames(64, 36, None) else { return };
    let none = VideoEffects::default();
    let full = Some(Rect::new(0.0, 0.0, 64.0, 36.0));
    let bottom = || layer(solid(64, 36, RED), &none, Affine::IDENTITY, full, 1.0, 0.0);
    let quarter = Some(Rect::new(32.0, 18.0, 64.0, 36.0));
    let grey = |transform, alpha, black| layer(solid(32, 18, GREY), &none, transform, quarter, alpha, black);
    // A picture in picture: grey, 32 × 18, in the bottom right quarter over red.
    let (yuv, l) = composite(&mut gpu, &[bottom(), grey(Affine::translate(32.0, 18.0), 1.0, 0.0)], "pip.png");
    assert!(near(nv12_at(&yuv, &l, 8, 8), RED, 4), "{:?}", nv12_at(&yuv, &l, 8, 8));
    assert!(near(nv12_at(&yuv, &l, 48, 26), GREY, 3), "{:?}", nv12_at(&yuv, &l, 48, 26));
    assert!(near(nv12_at(&yuv, &l, 28, 26), RED, 4));
    // Half faded in (a crossfade's middle): between the two.
    let (yuv, l) = composite(&mut gpu, &[bottom(), grey(Affine::translate(32.0, 18.0), 0.5, 0.0)], "crossfade.png");
    let (y, cb, cr) = nv12_at(&yuv, &l, 48, 26);
    assert!(y > RED.0 + 15 && y < GREY.0 - 15 && cr > 140 && cr < 230 && cb > 105, "{:?}", (y, cb, cr));
    // Half through black (a fade to black's middle), the black on that layer only.
    let (yuv, l) = composite(&mut gpu, &[bottom(), grey(Affine::translate(32.0, 18.0), 1.0, 0.5)], "fade-to-black.png");
    let (y, cb, cr) = nv12_at(&yuv, &l, 48, 26);
    assert!(y > BLACK.0 + 15 && y < GREY.0 - 15 && (cb - 128).abs() <= 3 && (cr - 128).abs() <= 3, "{:?}", (y, cb, cr));
    assert!(near(nv12_at(&yuv, &l, 8, 8), RED, 4));
    // Sliding in from the right of its place: half of it in, the rest clipped away.
    let (yuv, l) = composite(&mut gpu, &[bottom(), grey(Affine::translate(48.0, 18.0), 1.0, 0.0)], "slide.png");
    assert!(near(nv12_at(&yuv, &l, 40, 26), RED, 4), "{:?}", nv12_at(&yuv, &l, 40, 26));
    assert!(near(nv12_at(&yuv, &l, 56, 26), GREY, 3), "{:?}", nv12_at(&yuv, &l, 56, 26));
    let (yuv, l) = composite(&mut gpu, &[grey(Affine::translate(56.0, 18.0), 1.0, 0.0)], "slide-out.png");
    assert!(near(nv12_at(&yuv, &l, 60, 26), GREY, 3) && near(nv12_at(&yuv, &l, 8, 8), BLACK, 2));
    // Nothing: black.
    let (yuv, l) = composite(&mut gpu, &[], "empty.png");
    assert!(near(nv12_at(&yuv, &l, 32, 18), BLACK, 2));
}

#[test]
fn composition_effects_draw_over_the_composited_picture_once_and_a_shared_lut_is_one_table() {
    // Its colours and size: the layers composited at 64 × 36, then desaturated and made 72 high (128 × 72).
    let Some(mut gpu) = frames(128, 72, None) else { return };
    let none = VideoEffects::default();
    let layers = [
        layer(solid(64, 36, RED), &none, Affine::IDENTITY, None, 1.0, 0.0),
        layer(solid(32, 18, GREY), &none, Affine::translate(32.0, 18.0), None, 1.0, 0.0),
    ];
    let effects = VideoEffects::new(vec![
        Presentation::create_for_height(72).into(),
        HslAdjustment::Builder().adjust_saturation(-100.0).build().into(),
    ]);
    let look = effects.look(LookHdr::KeepHdr);
    let layout = YuvLayout::packed(128, 72, false);
    let picture =
        Picture { size: (64, 36), layers: &layers, effects: &effects, look: look.as_ref(), t_us: 0, scale: 1.0 };
    let yuv = gpu.render(&picture, &layout).expect("a picture");
    save("composition-effects.png", &nv12_to_rgba(&yuv, &layout), 128, 72);
    let was_red = nv12_at(&yuv, &layout, 16, 16);
    assert!((was_red.1 - 128).abs() <= 3 && (was_red.2 - 128).abs() <= 3 && was_red.0 > 40, "{was_red:?}");
    assert!(near(nv12_at(&yuv, &layout, 100, 56), GREY, 4), "{:?}", nv12_at(&yuv, &layout, 100, 56));
    // An overlay alone: drawn over the layers in the same pass, at the picture's size.
    let caption = TextOverlay::create_static_text_overlay("K", StaticOverlaySettings::Builder().build())
        .with_style(TextStyle { font_size: 20.sp(), ..TextStyle::default() });
    let overlay = VideoEffects::new(vec![OverlayEffect::new(vec![TextureOverlay::from(caption)]).into()]);
    let Some(mut gpu) = frames(64, 36, None) else { return };
    let layout = YuvLayout::packed(64, 36, false);
    let picture = Picture { size: (64, 36), layers: &layers[..1], effects: &overlay, look: None, t_us: 0, scale: 1.0 };
    let yuv = gpu.render(&picture, &layout).expect("a picture");
    save("composition-overlay.png", &nv12_to_rgba(&yuv, &layout), 64, 36);
    let bright = (6..30).flat_map(|y| (16..48).map(move |x| (x, y))).any(|(x, y)| nv12_at(&yuv, &layout, x, y).0 > 200);
    assert!(bright && near(nv12_at(&yuv, &layout, 2, 2), RED, 4), "no caption drawn");
    // One LUT (an inversion, from its values) shared by two layers: both through it (red becomes cyan), its table
    // one.
    let values =
        (0..8).flat_map(|i| [1.0 - (i & 1) as f32, 1.0 - ((i >> 1) & 1) as f32, 1.0 - (i >> 2) as f32]).collect();
    let invert = SingleColorLut::from_values(2, values).unwrap();
    let (a, b) = (VideoEffects::new(vec![invert.clone().into()]), VideoEffects::new(vec![invert.into()]));
    let shared = [
        layer(solid(64, 36, RED), &a, Affine::IDENTITY, None, 1.0, 0.0),
        layer(solid(32, 18, RED), &b, Affine::translate(32.0, 18.0), None, 1.0, 0.0),
    ];
    let table = |l: &Layer| l.look.as_ref().and_then(|k| k.lut.clone()).expect("a table");
    assert!(Arc::ptr_eq(&table(&shared[0]), &table(&shared[1])));
    let (yuv, l) = composite(&mut gpu, &shared, "shared-lut.png");
    for (x, y) in [(8, 8), (48, 26)] {
        let (_, cb, cr) = nv12_at(&yuv, &l, x, y);
        assert!(cr < 100 && cb > 128, "not inverted at {x},{y}: {:?}", nv12_at(&yuv, &l, x, y));
    }
}

#[test]
fn a_preview_s_picture_is_the_export_s_drawn_smaller_as_rgba() {
    // (stage 20) The composition player's pictures: the same layers laid out at the export's 64 × 36, drawn at
    // half its size (32 × 18) as RGBA — the picture in picture where the export has it, its colours (BT.709's red
    // and grey) in full range.
    let Some(mut preview) = frames(32, 18, None) else { return };
    let none = VideoEffects::default();
    let full = Some(Rect::new(0.0, 0.0, 64.0, 36.0));
    let quarter = Some(Rect::new(32.0, 18.0, 64.0, 36.0));
    let layers = [
        layer(solid(64, 36, RED), &none, Affine::IDENTITY, full, 1.0, 0.0),
        layer(solid(32, 18, GREY), &none, Affine::translate(32.0, 18.0), quarter, 1.0, 0.0),
    ];
    let picture = Picture { size: (64, 36), layers: &layers, effects: &none, look: None, t_us: 0, scale: 0.5 };
    assert_eq!(picture.drawn_size(), (32, 18));
    let rgba = preview.render_rgba(&picture).expect("a picture");
    assert_eq!(rgba.len(), 32 * 18 * 4);
    save("preview.png", &rgba, 32, 18);
    let at = |x: usize, y: usize| {
        let p = &rgba[(y * 32 + x) * 4..];
        (p[0] as i32, p[1] as i32, p[2] as i32)
    };
    let (red, grey) = ((255, 0, 0), (128, 128, 128));
    assert!(near(at(4, 4), red, 8), "{:?}", at(4, 4));
    assert!(near(at(14, 13), red, 8), "{:?}", at(14, 13));
    assert!(near(at(24, 13), grey, 6), "{:?}", at(24, 13));
    assert!(rgba.as_chunks::<4>().0.iter().all(|p| p[3] == 255), "opaque");
}
