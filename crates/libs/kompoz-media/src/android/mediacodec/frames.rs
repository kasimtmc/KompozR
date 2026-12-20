//! The MediaCodec engine's decoded pictures as V7's frames: an ImageReader's image of the decoder's private format
//! handed over as its AHardwareBuffer (imported by the Vulkan renderer through a YCbCr conversion; the image kept,
//! and its reader with it, until the renderer is done), or — where the renderer can't import those, and for
//! thumbnails — an image in memory (YUV 4:2:0, 8 or 10 bits) copied once into planes the renderer uploads.
//!
//! An FFI module: its `unsafe` is here, each block saying why it holds.

#![allow(unsafe_code)]

use super::ffi::*;
use crate::android::media3::VideoDescription;
use kompoz_media_engine::{GpuVideoFrame, PlaneLayout, VideoPixelFormat};
use std::sync::Arc;

/// AIMAGE_FORMAT_YCBCR_P010 (API 31): 10-bit 4:2:0, luma then interleaved chroma, 16-bit samples.
pub const AIMAGE_FORMAT_YCBCR_P010: i32 = 0x36;

/// A hardware frame's image and its buffer's reference, let go of (the image back to its reader) when the renderer
/// is done with the frame; the reader kept alive until then.
struct HeldImage {
    image: Option<Image>,
    buffer: *mut AHardwareBuffer,
    _reader: Arc<ImageReader>,
}

// SAFETY: an AHardwareBuffer reference and an AImage may be let go of from any thread.
unsafe impl Send for HeldImage {}

impl Drop for HeldImage {
    fn drop(&mut self) {
        // SAFETY: the reference taken for the frame, let go of once; then the image (before its reader).
        unsafe { AHardwareBuffer_release(self.buffer) };
        self.image.take();
    }
}

/// `desc`'s geometry (crop, turn, pixels' shape) given to `frame` of an image `size` big with `crop`.
fn shape(frame: &mut GpuVideoFrame, desc: &VideoDescription, size: (i32, i32), crop: (i32, i32, i32, i32)) {
    let (l, t, r, b) = crop;
    let visible =
        if r > l && b > t { (l, t, (r - l).min(size.0 - l), (b - t).min(size.1 - t)) } else { (0, 0, size.0, size.1) };
    frame.visible = visible;
    frame.quarter_turns = desc.quarter_turns;
    let shown = ((visible.2 as f32 * desc.pixel_ratio).round() as i32, visible.3);
    frame.display_size = if desc.quarter_turns & 1 == 1 { (shown.1, shown.0) } else { shown };
}

/// A frame of an image of the decoder's private format (its AHardwareBuffer handed over where it is).
pub fn hardware_frame(image: Image, reader: Arc<ImageReader>, desc: &VideoDescription) -> Option<GpuVideoFrame> {
    let buffer = image.hardware_buffer();
    if buffer.is_null() {
        return None;
    }
    // SAFETY: the image's buffer, referenced for the frame (let go of by HeldImage).
    unsafe { AHardwareBuffer_acquire(buffer) };
    // (the buffer's own size, which the renderer imports: a decoder's is aligned — 1366 × 766 pictures come in
    // 1376 × 768 buffers on Snapdragon 8 Gen 3 — the picture its crop; the image's size is the reader's, and taken
    // for the buffer's it squeezed the padding into the picture)
    let size = hardware_buffer_size(buffer);
    let crop = image.crop();
    let held = HeldImage { image: Some(image), buffer, _reader: reader };
    let mut frame = desc.frame(buffer as usize, 0, size, crop, held);
    // (V7's frame shapes it the same way; the crop clamped to the buffer here too)
    shape(&mut frame, desc, size, crop);
    Some(frame)
}

/// A frame of an image in memory (YUV_420_888 8-bit as I420, P010 as P010), its planes copied.
pub fn planes_frame(image: &Image, format: i32, desc: &VideoDescription) -> Option<GpuVideoFrame> {
    let (w, h) = image.size();
    if w <= 0 || h <= 0 {
        return None;
    }
    let (cw, ch) = (((w + 1) / 2) as usize, ((h + 1) / 2) as usize);
    let (wu, hu) = (w as usize, h as usize);
    let (y, y_row, _) = image.plane(0)?;
    let (u, u_row, u_pixel) = image.plane(1)?;
    let (v, v_row, v_pixel) = image.plane(2)?;
    let at = |data: &[u8], i: usize| data.get(i).copied().unwrap_or(0);
    let (pixel_format, data, planes) = if format == AIMAGE_FORMAT_YCBCR_P010 {
        // Luma rows of 16-bit samples, then chroma rows of interleaved Cb Cr (from the U plane: P010's layout).
        let mut data = Vec::with_capacity(wu * hu * 2 + cw * ch * 4);
        for row in 0..hu {
            let start = row * y_row;
            data.extend((0..wu * 2).map(|i| at(y, start + i)));
        }
        for row in 0..ch {
            for col in 0..cw {
                let ui = row * u_row + col * u_pixel;
                let vi = row * v_row + col * v_pixel;
                data.extend_from_slice(&[at(u, ui), at(u, ui + 1), at(v, vi), at(v, vi + 1)]);
            }
        }
        let planes =
            vec![PlaneLayout { offset: 0, stride: wu * 2 }, PlaneLayout { offset: wu * hu * 2, stride: cw * 4 }];
        (VideoPixelFormat::P010, data, planes)
    } else {
        let mut data = Vec::with_capacity(wu * hu + cw * ch * 2);
        for row in 0..hu {
            let start = row * y_row;
            data.extend((0..wu).map(|i| at(y, start + i)));
        }
        for (plane, row_stride, pixel) in [(u, u_row, u_pixel), (v, v_row, v_pixel)] {
            for row in 0..ch {
                data.extend((0..cw).map(|col| at(plane, row * row_stride + col * pixel)));
            }
        }
        let planes = vec![
            PlaneLayout { offset: 0, stride: wu },
            PlaneLayout { offset: wu * hu, stride: cw },
            PlaneLayout { offset: wu * hu + cw * ch, stride: cw },
        ];
        (VideoPixelFormat::I420, data, planes)
    };
    let mut frame = GpuVideoFrame::from_planes(w, h, pixel_format, desc.color, data, planes);
    shape(&mut frame, desc, (w, h), image.crop());
    Some(frame)
}
