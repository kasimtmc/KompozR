//! Decoded frames in bitmaps and pictures alike: a frame a bitmap shows is the renderer's until its pixels are
//! replaced (kompoz-graphics' bitmap content, which this library's frames are), and an HDR picture's file is tone
//! mapped as a video's frame is (kompoz-graphics' images and this library's CPU conversion agree).

use kompoz_graphics::colorspace::{ColorSpaces, Rgb};
use kompoz_graphics::{ImageBitmap, ImageBitmapConfig};
use kompoz_video::{
    ColorPrimaries, ColorRange, ColorTransfer, GpuVideoFrame, PlaneLayout, VideoBitmap, VideoBuffer, VideoColor,
    VideoPixelFormat, cpu,
};
use std::sync::Arc;

#[test]
fn a_decoders_frame_is_the_renderers_until_replaced() {
    let srgb: &Rgb = &ColorSpaces::Srgb;
    let frame = || {
        Arc::new(GpuVideoFrame::new(
            2,
            1,
            VideoPixelFormat::Rgba8,
            VideoColor::BT709,
            VideoBuffer::Web { source: 7 },
            None,
        ))
    };
    let b = ImageBitmap::new(2, 1, ImageBitmapConfig::Argb8888, true, srgb);
    assert!(b.video_frame().is_none());
    // A frame the renderer converts on the GPU: a new version only the renderer has.
    let f = frame();
    assert!(b.show_video_frame(f.clone()));
    assert!(b.version() == 2 && !b.pixels_current() && b.video_frame().is_some_and(|v| Arc::ptr_eq(&v, &f)));
    // Read back (a store that isn't a draw): still that frame.
    b.store(&[255; 8], false);
    assert!(b.pixels_current() && b.video_frame().is_some());
    // Pixels of its own, or drawn into: no longer the decoder's.
    assert!(b.replace_pixels(vec![0; 8]));
    assert!(b.video_frame().is_none());
    assert!(b.show_video_frame(frame()));
    b.drawn_on_renderer();
    assert!(b.video_frame().is_none());
    // Only an Argb8888 one.
    let mask = ImageBitmap::new(2, 1, ImageBitmapConfig::Alpha8, true, srgb);
    assert!(!mask.show_video_frame(frame()) && mask.video_frame().is_none());
}

#[test]
fn an_hdr_picture_is_tone_mapped_as_a_videos_frame() {
    for transfer in [ColorTransfer::Pq, ColorTransfer::Hlg] {
        let pixels = [[0, 0, 0], [100, 100, 100], [148, 148, 148], [190, 60, 30], [40, 200, 90], [255, 255, 255]];
        for p in pixels {
            let color = VideoColor {
                transfer,
                primaries: ColorPrimaries::Bt2020,
                range: ColorRange::Full,
                ..VideoColor::BT709
            };
            let frame = GpuVideoFrame::from_planes(
                1,
                1,
                VideoPixelFormat::Rgba8,
                color,
                vec![p[0] as u8, p[1] as u8, p[2] as u8, 255],
                vec![PlaneLayout { offset: 0, stride: 4 }],
            );
            let (_, _, want) = cpu::to_rgba(&frame, Default::default()).unwrap();
            let got = kompoz_graphics::hdr_picture_pixel(transfer == ColorTransfer::Hlg, p).unwrap();
            assert!(got.iter().zip(&want).all(|(a, b)| a.abs_diff(*b) <= 1), "{transfer:?} {p:?}: {got:?} {want:?}");
        }
    }
}
