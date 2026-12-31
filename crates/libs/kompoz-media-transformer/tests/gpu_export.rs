//! An export's pictures drawn on the GPU as the export draws them (a renderer of its own drawing into a texture, read
//! back, made NV12 or P010): a decoded frame's colours kept, effects' geometry, look and overlays applied, HDR kept.
//! Skipped where the system has no GPU device (lavapipe counts) unless `KOMPOZ_GPU_REQUIRED` is set. The pictures
//! are written to `target/one-transformer/` (before.png, after.png).

use kompoz_graphics::UnitExt;
use kompoz_media_effect::{
    HslAdjustment, OverlayEffect, Presentation, StaticOverlaySettings, TextOverlay, TextureOverlay, VideoEffects,
};
use kompoz_media_engine::export::YuvLayout;
use kompoz_media_transformer::gpu::GpuFrames;
use kompoz_text::TextStyle;
use kompoz_video::{
    ColorPrimaries, ColorTransfer, GpuVideoFrame, LookHdr, PlaneLayout, VideoColor, VideoPixelFormat, YCbCrMatrix,
};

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
    // Tone mapped to SDR instead: an 8-bit picture whose white is (near) the top.
    let Some(mut gpu) = frames(32, 16, None) else { return };
    let look = kompoz_video::VideoLook { lut: None, hdr: LookHdr::ToneMapToSdr };
    let layout = YuvLayout::packed(32, 16, false);
    let sdr = gpu.render_frame(frame(), &VideoEffects::default(), Some(&look), 0, &layout).expect("a picture");
    let (white, bright) = (nv12_at(&sdr, &layout, 4, 8).0, nv12_at(&sdr, &layout, 28, 8).0);
    assert!(white > 150 && bright >= white, "{white} {bright}");
}
