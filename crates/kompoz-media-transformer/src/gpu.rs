//! An export's pictures drawn on the GPU: a renderer of its own on a device drawing only into textures (made on the
//! export's thread), each decoded frame converted by it as a player's is (its look — the colour effects, HDR kept
//! or tone mapped — applied by the video pass's table), drawn through the effects' geometry with their overlays
//! into a target of the output's size, read back and made what the encoder takes.
//!
//! The target: SDR, 8 bits (made NV12); HDR, half floats (the renderer's HDR target: nothing tone mapped, 1.0 SDR
//! white), made P010 in the output's transfer (PQ or HLG).

use crate::yuv;
use kompoz_gpu::Renderer;
use kompoz_gpu::VideoTarget;
use kompoz_gpu::device::{self, ClearColor, Format, IRect, Surface, Texture, TextureUsage};
use kompoz_graphics::colorspace::ColorSpaces;
use kompoz_graphics::video::grading::HDR_LOOK_EXPORT_SIZE;
use kompoz_graphics::video::{ColorTransfer, ColorTransform, GpuVideoFrame, VideoLook, resolve_with_look};
use kompoz_graphics::{ImageBitmap, ImageBitmapConfig};
use kompoz_media_effect::{Affine, FramePlan, OverlayText, VideoEffects};
use kompoz_media_engine::export::YuvLayout;
use std::sync::Arc;

/// What draws an export's pictures.
pub struct GpuFrames {
    renderer: Renderer,
    target: Texture,
    /// The output's transfer when HDR (PQ or HLG), none: SDR.
    hdr: Option<ColorTransfer>,
    text: OverlayText,
    /// The bitmap the decoded frame is shown in (kept while frames are of its size).
    bitmap: Option<ImageBitmap>,
    /// The last look's table, by the transfer it was made for.
    lut: Option<(ColorTransfer, Option<VideoLook>, Option<Arc<kompoz_graphics::video::VideoLut>>)>,
}

impl GpuFrames {
    /// A renderer drawing `width` × `height` pictures, HDR in `hdr`'s transfer where given.
    pub fn new(width: i32, height: i32, hdr: Option<ColorTransfer>) -> Result<GpuFrames, String> {
        let surface = Surface { drawable_size: Some(Box::new(move || (width, height))), ..Surface::default() };
        let device = device::create(device::NATIVE_BACKEND, surface)?;
        let mut renderer = Renderer::new(device).ok_or("the GPU renderer couldn't be made")?;
        let format = if hdr.is_some() { Format::Rgba16f } else { Format::Rgba8 };
        let target = renderer
            .device_mut()
            .create_texture(width, height, format, TextureUsage::SAMPLED | TextureUsage::RENDER_TARGET)
            .ok_or_else(|| format!("no {width} × {height} render target"))?;
        renderer.set_video_target(VideoTarget {
            hdr: hdr.is_some(),
            sdr_white_nits: kompoz_graphics::video::grading::LOOK_SDR_WHITE,
            // (nothing tone mapped: the encoder takes what the content has)
            peak_nits: 10_000.0,
            headroom: 10_000.0 / kompoz_graphics::video::grading::LOOK_SDR_WHITE,
            wide_gamut: false,
        });
        Ok(GpuFrames { renderer, target, hdr, text: OverlayText::system(), bitmap: None, lut: None })
    }

    /// Whether the device takes decoders' hardware buffers (else frames come in memory).
    pub fn imports_hardware_buffers(&self) -> bool {
        self.renderer.device().imports_hardware_buffers()
    }

    /// `frame` drawn through `effects` (geometry and overlays at `t_out_us` of the output; its colours by `look`),
    /// fitted into the output, made `layout`'s YCbCr.
    pub fn render(
        &mut self,
        frame: GpuVideoFrame,
        effects: &VideoEffects,
        look: Option<&VideoLook>,
        t_out_us: i64,
        layout: &YuvLayout,
    ) -> Result<Vec<u8>, String> {
        let transfer = frame.color.transfer;
        let lut = match &self.lut {
            Some((t, l, lut)) if *t == transfer && l.as_ref() == look => lut.clone(),
            _ => {
                let peak = frame.content_peak(1000.0);
                let lut =
                    resolve_with_look(&ColorTransform::None, look, transfer, HDR_LOOK_EXPORT_SIZE, peak).map(Arc::new);
                self.lut = Some((transfer, look.cloned(), lut.clone()));
                lut
            }
        };
        frame.set_lut(lut);
        let (dw, dh) = frame.display_size;
        let (dw, dh) = (dw.max(1), dh.max(1));
        if self.bitmap.as_ref().is_none_or(|b| (b.width(), b.height()) != (dw, dh)) {
            self.bitmap = ImageBitmap::try_new(dw, dh, ImageBitmapConfig::Argb8888, false, &ColorSpaces::Srgb);
        }
        let bitmap = self.bitmap.clone().ok_or("no bitmap for the frame")?;
        bitmap.show_video_frame(Arc::new(frame));
        let plan = effects.plan(dw as f32, dh as f32, t_out_us);
        let place = fit(&plan, self.target.width() as f32, self.target.height() as f32);
        let (w, h) = (self.target.width(), self.target.height());
        let target = self.target.id();
        let r = &mut self.renderer;
        r.device_mut().begin_frame();
        r.begin_target(target, Some(ClearColor::new(0.0, 0.0, 0.0, 1.0)));
        effects.draw(r, Some(&bitmap), &plan, place, t_out_us, true, &self.text);
        r.end_target();
        r.flush();
        let pixels = r.device_mut().read_pixels(target, IRect::new(0, 0, w, h));
        r.device_mut().end_frame(false);
        r.end_frame();
        let bytes = if self.hdr.is_some() { 8 } else { 4 };
        if pixels.len() < (w * h) as usize * bytes {
            return Err("the GPU's picture couldn't be read back".into());
        }
        Ok(match self.hdr {
            Some(t) => yuv::half_floats_to_p010(&pixels, layout, t),
            None => yuv::rgba8_to_nv12(&pixels, layout),
        })
    }
}

/// The transform putting `plan`'s output into a `w` × `h` frame: as it is where it is that size, else fitted and
/// centred (an item of another size than the export's first one).
pub fn fit(plan: &FramePlan, w: f32, h: f32) -> Affine {
    let (pw, ph) = plan.output_size();
    if (pw - w).abs() < 0.5 && (ph - h).abs() < 0.5 {
        return Affine::IDENTITY;
    }
    let s = (w / pw).min(h / ph);
    Affine::scale(s, s).then(Affine::translate((w - pw * s) / 2.0, (h - ph * s) / 2.0))
}
