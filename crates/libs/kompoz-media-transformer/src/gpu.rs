//! An export's pictures drawn on the GPU: a renderer of its own on a device drawing only into textures (made on the
//! export's thread). Each layer's decoded frame is converted as a player's is (its look — the item's colour
//! effects, HDR kept or tone mapped — applied by the video pass's table; one table, one texture, for every frame of
//! one look), drawn through its item's effects' geometry with their overlays, placed (its transform, clip and
//! alpha; black over it while it fades through black), the layers bottom first; then the composition's effects,
//! once, over the composited picture; read back and made what the encoder takes.
//!
//! The composition's overlays alone are drawn into the same picture. Its colour or geometry effects need the
//! composited picture as a frame of its own: it is drawn into a texture of the composited size, read back and drawn
//! again as a frame (SDR: its RGBA; HDR: P010 in the output's transfer) through them — Media3's order (item effects,
//! compositing, composition effects), at the cost of a read back and an upload.
//!
//! The target: SDR, 8 bits (made NV12); HDR, half floats (the renderer's HDR target: nothing tone mapped, 1.0 SDR
//! white), made P010 in the output's transfer (PQ or HLG).

use crate::pipeline::{Layer, Picture};
use crate::yuv;
use kompoz_gpu::Renderer;
use kompoz_gpu::VideoTarget;
use kompoz_gpu::device::{self, ClearColor, Format, IRect, Surface, Texture, TextureUsage};
use kompoz_graphics::colorspace::ColorSpaces;
use kompoz_graphics::{Color, ImageBitmap, ImageBitmapConfig, Rect};
use kompoz_media_effect::{Affine, FramePlan, OverlayText, VideoEffects};
use kompoz_media_engine::export::YuvLayout;
use kompoz_ui::graphics_context::{GraphicsContext, LayerTransform};
use kompoz_video::VideoBitmap;
use kompoz_video::grading::HDR_LOOK_EXPORT_SIZE;
use kompoz_video::{
    ColorPrimaries, ColorRange, ColorTransfer, ColorTransform, GpuVideoFrame, PlaneLayout, VideoColor, VideoLook,
    VideoLut, VideoPixelFormat, YCbCrMatrix, resolve_with_look,
};
use std::sync::Arc;

/// A look's table as the renderer takes it, by what it was made from: the frame's transfer, the look's HDR handling
/// and its table (the same `Arc`: a LUT shared by several items is one table, one texture).
struct CachedLut {
    transfer: ColorTransfer,
    hdr: Option<kompoz_video::LookHdr>,
    table: usize,
    lut: Option<Arc<VideoLut>>,
}

/// The tables kept (a few looks at once: the layers', the composition's).
const LUTS_KEPT: usize = 16;

/// What draws an export's pictures.
pub struct GpuFrames {
    renderer: Renderer,
    target: Texture,
    /// The output's transfer when HDR (PQ or HLG), none: SDR.
    hdr: Option<ColorTransfer>,
    text: OverlayText,
    /// The bitmaps the layers' frames are shown in, a layer each (kept while frames are of their size).
    bitmaps: Vec<ImageBitmap>,
    /// The composited picture, where the composition's effects draw it again: its texture and bitmap.
    composite: Option<(Texture, Option<ImageBitmap>)>,
    luts: Vec<CachedLut>,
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
            sdr_white_nits: kompoz_video::grading::LOOK_SDR_WHITE,
            // (nothing tone mapped: the encoder takes what the content has)
            peak_nits: 10_000.0,
            headroom: 10_000.0 / kompoz_video::grading::LOOK_SDR_WHITE,
            wide_gamut: false,
        });
        Ok(GpuFrames {
            renderer,
            target,
            hdr,
            text: OverlayText::system(),
            bitmaps: Vec::new(),
            composite: None,
            luts: Vec::new(),
        })
    }

    /// Whether the device takes decoders' hardware buffers (else frames come in memory).
    pub fn imports_hardware_buffers(&self) -> bool {
        self.renderer.device().imports_hardware_buffers()
    }

    /// One frame alone: `frame` drawn through `effects` (geometry and overlays at `t_out_us` of the output; its
    /// colours by `look`), fitted into the output, made `layout`'s YCbCr.
    pub fn render_frame(
        &mut self,
        frame: GpuVideoFrame,
        effects: &VideoEffects,
        look: Option<&VideoLook>,
        t_out_us: i64,
        layout: &YuvLayout,
    ) -> Result<Vec<u8>, String> {
        let (dw, dh) = (frame.display_size.0.max(1) as f32, frame.display_size.1.max(1) as f32);
        let plan = effects.plan(dw, dh, t_out_us);
        let size = (self.target.width(), self.target.height());
        let layer = Layer {
            frame: Arc::new(frame),
            effects: effects.clone(),
            look: look.cloned(),
            placement: crate::compositor::LayerPlacement {
                transform: fit(&plan, size.0 as f32, size.1 as f32),
                clip: None,
                alpha: 1.0,
            },
            black: 0.0,
        };
        let none = VideoEffects::default();
        let picture = Picture {
            size,
            layers: std::slice::from_ref(&layer),
            effects: &none,
            look: None,
            t_us: t_out_us,
            scale: 1.0,
        };
        self.render(&picture, layout)
    }

    /// `picture` drawn (its layers bottom first, then the composition's effects over them), made `layout`'s YCbCr.
    pub fn render(&mut self, picture: &Picture<'_>, layout: &YuvLayout) -> Result<Vec<u8>, String> {
        let pixels = self.draw(picture)?;
        Ok(match self.hdr {
            Some(t) => yuv::half_floats_to_p010(&pixels, layout, t),
            None => yuv::rgba8_to_nv12(&pixels, layout),
        })
    }

    /// (stage 20) `picture` drawn as [`render`](Self::render) draws it, as straight RGBA, 8 bits a channel (a
    /// preview's frame); an HDR renderer's: an error (a preview draws SDR).
    pub fn render_rgba(&mut self, picture: &Picture<'_>) -> Result<Vec<u8>, String> {
        if self.hdr.is_some() {
            return Err("an HDR renderer draws half floats, not RGBA".into());
        }
        self.draw(picture)
    }

    /// `picture` drawn into the target, read back (its pixels: RGBA8, or half floats for HDR).
    fn draw(&mut self, picture: &Picture<'_>) -> Result<Vec<u8>, String> {
        let (cw, ch) = (picture.size.0.max(1), picture.size.1.max(1));
        // (stage 20: a preview's picture drawn smaller, its layers and overlays placed in `size`'s pixels, scaled)
        let (sw, sh) = picture.drawn_size();
        let scale = sw as f32 / cw as f32;
        let (w, h) = (self.target.width(), self.target.height());
        let comp_plan = picture.effects.plan(cw as f32, ch as f32, picture.t_us);
        // (the composition's colour or geometry: the composited picture drawn again through them)
        let again = picture.look.is_some() || !comp_plan.steps.is_empty() || (sw, sh) != (w, h);
        let target = if again { self.composite_target(sw, sh)? } else { self.target.id() };
        self.renderer.device_mut().begin_frame();
        self.renderer.begin_target(target, Some(ClearColor::new(0.0, 0.0, 0.0, 1.0)));
        let scaled = (scale - 1.0).abs() > 1e-6;
        if scaled {
            self.renderer.push_transform(&Affine::scale(scale, scale).to_matrix());
        }
        for (i, layer) in picture.layers.iter().enumerate() {
            self.draw_layer(i, layer, picture.t_us, (cw as f32, ch as f32))?;
        }
        if !again {
            let plan = FramePlan::identity(cw as f32, ch as f32);
            picture.effects.draw(&mut self.renderer, None, &plan, Affine::IDENTITY, picture.t_us, false, &self.text);
        }
        if scaled {
            self.renderer.pop_transform();
        }
        self.renderer.end_target();
        self.renderer.flush();
        let mut pixels = self.renderer.device_mut().read_pixels(target, IRect::new(0, 0, sw, sh));
        self.renderer.device_mut().end_frame(false);
        self.renderer.end_frame();
        // (the frames shown go back to their decoders: no layer keeps one past its picture)
        self.bitmaps.truncate(picture.layers.len());
        let bytes = if self.hdr.is_some() { 8 } else { 4 };
        if pixels.len() < (sw * sh) as usize * bytes {
            return Err("the GPU's picture couldn't be read back".into());
        }
        if again {
            let frame = self.as_frame(pixels, sw, sh);
            pixels = self.draw_composited(frame, picture, &comp_plan)?;
        }
        if pixels.len() < (w * h) as usize * bytes {
            return Err("the GPU's picture couldn't be read back".into());
        }
        Ok(pixels)
    }

    /// The texture the composited picture is drawn into, `w` × `h` (made again where the size changes).
    fn composite_target(&mut self, w: i32, h: i32) -> Result<kompoz_gpu::device::TextureId, String> {
        if self.composite.as_ref().is_none_or(|(t, _)| (t.width(), t.height()) != (w, h)) {
            let format = if self.hdr.is_some() { Format::Rgba16f } else { Format::Rgba8 };
            let usage = TextureUsage::SAMPLED | TextureUsage::RENDER_TARGET;
            let texture = self
                .renderer
                .device_mut()
                .create_texture(w, h, format, usage)
                .ok_or_else(|| format!("no {w} × {h} render target"))?;
            self.composite = Some((texture, None));
        }
        Ok(self.composite.as_ref().map(|(t, _)| t.id()).unwrap())
    }

    /// The composited picture read back as a frame: SDR its RGBA; HDR P010 in the output's transfer (BT.2020), as an
    /// HDR video's frames come.
    fn as_frame(&self, pixels: Vec<u8>, w: i32, h: i32) -> GpuVideoFrame {
        match self.hdr {
            None => {
                let color = VideoColor { range: ColorRange::Full, ..VideoColor::BT709 };
                let planes = vec![PlaneLayout { offset: 0, stride: w as usize * 4 }];
                GpuVideoFrame::from_planes(w, h, VideoPixelFormat::Rgba8, color, pixels, planes)
            }
            Some(t) => {
                let layout = YuvLayout::packed(w, h, true);
                let p010 = yuv::half_floats_to_p010(&pixels, &layout, t);
                let color = VideoColor {
                    matrix: YCbCrMatrix::Bt2020,
                    transfer: t,
                    primaries: ColorPrimaries::Bt2020,
                    ..VideoColor::BT709
                };
                let planes = vec![
                    PlaneLayout { offset: 0, stride: layout.stride },
                    PlaneLayout { offset: layout.stride * layout.slice_height, stride: layout.stride },
                ];
                GpuVideoFrame::from_planes(w, h, VideoPixelFormat::P010, color, p010, planes)
            }
        }
    }

    /// The composited picture drawn through the composition's effects into the output, read back.
    fn draw_composited(
        &mut self,
        frame: GpuVideoFrame,
        picture: &Picture<'_>,
        plan: &FramePlan,
    ) -> Result<Vec<u8>, String> {
        let peak = frame.content_peak(1000.0);
        frame.set_lut(self.lut_for(frame.color.transfer, picture.look, peak));
        let (cw, ch) = (frame.width, frame.height);
        let bitmap = {
            let slot = &mut self.composite.as_mut().ok_or("no composited picture")?.1;
            if slot.as_ref().is_none_or(|b| (b.width(), b.height()) != (cw, ch)) {
                *slot = ImageBitmap::try_new(cw, ch, ImageBitmapConfig::Argb8888, false, &ColorSpaces::Srgb);
            }
            slot.clone().ok_or("no bitmap for the composited picture")?
        };
        bitmap.show_video_frame(Arc::new(frame));
        let (w, h) = (self.target.width(), self.target.height());
        let place = fit(plan, w as f32, h as f32);
        let target = self.target.id();
        let r = &mut self.renderer;
        r.device_mut().begin_frame();
        r.begin_target(target, Some(ClearColor::new(0.0, 0.0, 0.0, 1.0)));
        picture.effects.draw(r, Some(&bitmap), plan, place, picture.t_us, true, &self.text);
        r.end_target();
        r.flush();
        let pixels = r.device_mut().read_pixels(target, IRect::new(0, 0, w, h));
        r.device_mut().end_frame(false);
        r.end_frame();
        Ok(pixels)
    }

    /// The renderer's table for a frame of `transfer` through `look` (made once per look and transfer).
    fn lut_for(&mut self, transfer: ColorTransfer, look: Option<&VideoLook>, peak: f32) -> Option<Arc<VideoLut>> {
        let table = look.and_then(|l| l.lut.as_ref()).map_or(0, |t| Arc::as_ptr(t) as usize);
        let hdr = look.map(|l| l.hdr);
        if let Some(c) = self.luts.iter().find(|c| c.transfer == transfer && c.hdr == hdr && c.table == table) {
            return c.lut.clone();
        }
        let lut = resolve_with_look(&ColorTransform::None, look, transfer, HDR_LOOK_EXPORT_SIZE, peak).map(Arc::new);
        if self.luts.len() >= LUTS_KEPT {
            self.luts.remove(0);
        }
        self.luts.push(CachedLut { transfer, hdr, table, lut: lut.clone() });
        lut
    }

    /// Layer `i` drawn into the picture being drawn (`size`: its size).
    fn draw_layer(&mut self, i: usize, layer: &Layer, t_us: i64, size: (f32, f32)) -> Result<(), String> {
        let frame = layer.frame.clone();
        let lut = self.lut_for(frame.color.transfer, layer.look.as_ref(), frame.content_peak(1000.0));
        frame.set_lut(lut);
        let (dw, dh) = (frame.display_size.0.max(1), frame.display_size.1.max(1));
        if self.bitmaps.len() <= i {
            let b = ImageBitmap::try_new(dw, dh, ImageBitmapConfig::Argb8888, false, &ColorSpaces::Srgb)
                .ok_or("no bitmap for the frame")?;
            self.bitmaps.push(b);
        } else if (self.bitmaps[i].width(), self.bitmaps[i].height()) != (dw, dh) {
            self.bitmaps[i] = ImageBitmap::try_new(dw, dh, ImageBitmapConfig::Argb8888, false, &ColorSpaces::Srgb)
                .ok_or("no bitmap for the frame")?;
        }
        let bitmap = self.bitmaps[i].clone();
        bitmap.show_video_frame(frame);
        let plan = layer.effects.plan(dw as f32, dh as f32, t_us);
        let p = layer.placement;
        let r = &mut self.renderer;
        if let Some(c) = p.clip {
            r.push_clip(c);
        }
        let group = p.alpha < 1.0;
        if group {
            let bounds = p.clip.unwrap_or(Rect::new(0.0, 0.0, size.0, size.1));
            r.push_layer(bounds, Default::default(), p.alpha.max(0.0), LayerTransform::default());
        }
        layer.effects.draw(r, Some(&bitmap), &plan, p.transform, t_us, false, &self.text);
        if layer.black > 0.0 {
            let (ow, oh) = plan.output_size();
            r.push_transform(&p.transform.to_matrix());
            r.fill_round_rect(
                Rect::new(0.0, 0.0, ow, oh),
                Default::default(),
                Color::new(0.0, 0.0, 0.0, layer.black.min(1.0)),
            );
            r.pop_transform();
        }
        if group {
            r.pop_layer();
        }
        if p.clip.is_some() {
            r.pop_clip();
        }
        Ok(())
    }
}

/// The transform putting `plan`'s output into a `w` × `h` frame: as it is where it is that size, else fitted and
/// centred (an item of another size than the export's first one).
pub fn fit(plan: &FramePlan, w: f32, h: f32) -> Affine {
    crate::compositor::fit_centred(plan.output_size(), (w, h))
}
