//! (stage 18) A decoder's frame drawn by the renderer into a native video layer's buffer: an Android
//! `AHardwareBuffer` an `ASurfaceControl` shows, a shared Direct3D 11 texture a DirectComposition swapchain presents
//! (the platforms' layers under the window's content, [`ExternalTarget`]). The frame is made RGB exactly as the
//! window's renderer makes it (its matrix, range, siting, curve, primaries, the colour transform's and the look's
//! LUT, HDR tone mapped to what the layer shows — each scene to its own peak where HDR10+ or Dolby Vision say it),
//! fitted into the buffer, black around, then encoded as the layer's buffer is (sRGB, scRGB, extended linear, PQ).
//!
//! A [`LayerDrawer`] draws with a renderer of its own; [`VideoLayerRenderer`] keeps one on a thread of its own (a
//! device is the thread's that made it), for the decoders' threads to hand their frames to.

use crate::GpuVideoFrame;
use crate::VideoBitmap;
use kompoz_gpu::device::{self, ClearColor, Device, ExternalTarget, Format, Texture, TextureId, TextureUsage};
use kompoz_gpu::renderer::{HdrEncoding, Renderer, VideoTarget};
use kompoz_graphics::colorspace::ColorSpaces;
use kompoz_graphics::{FilterQuality, ImageBitmap, ImageBitmapConfig, Rect};
use kompoz_ui::graphics_context::GraphicsContext;
use std::sync::Arc;
use std::sync::mpsc;

/// How a frame is drawn into a layer's buffer.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct LayerDraw {
    /// Where the frame goes in the buffer, px: x, y, width, height (its display size fitted; black around).
    pub rect: [f32; 4],
    /// What the layer shows: SDR (HDR tone mapped to SDR white) or HDR up to its peak.
    pub video: VideoTarget,
    /// How an HDR layer's buffer is encoded (none: SDR, the buffer's values sRGB-encoded as the renderer's are).
    pub encoding: Option<HdrEncoding>,
}

/// The rectangle a frame of `frame` (its display size) takes fitted into `target`, centred: x, y, width, height.
pub fn fitted(frame: (i32, i32), target: (i32, i32)) -> [f32; 4] {
    let (fw, fh) = (frame.0.max(1) as f32, frame.1.max(1) as f32);
    let (tw, th) = (target.0.max(1) as f32, target.1.max(1) as f32);
    let k = (tw / fw).min(th / fh);
    let (w, h) = ((fw * k).round(), (fh * k).round());
    [((tw - w) / 2.0).round(), ((th - h) / 2.0).round(), w, h]
}

/// What drawing frames into layers' buffers keeps between frames.
#[derive(Default)]
pub struct LayerScratch {
    /// The bitmap frames are shown through (made again for another display size).
    bitmap: Option<ImageBitmap>,
    /// An HDR frame's half floats before the buffer's encoding (the buffer's size).
    scratch: Option<Texture>,
}

/// A renderer drawing decoders' frames into layers' buffers.
pub struct LayerDrawer {
    renderer: Renderer,
    scratch: LayerScratch,
    /// The buffers imported, by what they are.
    imported: Vec<(ExternalTarget, TextureId)>,
}

impl LayerDrawer {
    /// A drawer with a renderer on `device`.
    pub fn new(device: Box<dyn Device>) -> Option<LayerDrawer> {
        Some(LayerDrawer { renderer: Renderer::new(device)?, scratch: LayerScratch::default(), imported: Vec::new() })
    }

    /// The renderer's device.
    pub fn device_mut(&mut self) -> &mut dyn Device {
        self.renderer.device_mut()
    }

    /// `target` as a texture `width` × `height` of `format` (imported once; none where the device can't).
    pub fn import(&mut self, target: ExternalTarget, width: i32, height: i32, format: Format) -> Option<TextureId> {
        if let Some(&(_, id)) = self.imported.iter().find(|t| t.0 == target) {
            if (id.width(), id.height(), id.format()) == (width, height, format) {
                return Some(id);
            }
            self.forget(target);
        }
        let id = self.renderer.device_mut().import_target(target, width, height, format)?;
        self.imported.push((target, id));
        Some(id)
    }

    /// An imported buffer let go of (before its owner frees it).
    pub fn forget(&mut self, target: ExternalTarget) {
        if let Some(i) = self.imported.iter().position(|t| t.0 == target) {
            let (_, id) = self.imported.swap_remove(i);
            self.renderer.device_mut().forget_target(id);
        }
    }

    /// `frame` drawn into `target` (all of it: black where the frame isn't) as `how` says; the GPU waited for (the
    /// target's API reads it next). False where the frame can't be drawn here.
    pub fn draw(&mut self, frame: &Arc<GpuVideoFrame>, target: TextureId, how: &LayerDraw) -> bool {
        self.scratch.draw(&mut self.renderer, frame, target, how)
    }
}

impl LayerScratch {
    /// `frame` drawn into `target` (all of it: black where the frame isn't) as `how` says; the GPU waited for (the
    /// target's API reads it next). False where the frame can't be drawn here.
    /// [`LayerDrawer::draw`] with `renderer`, outside its frames.
    pub fn draw(
        &mut self,
        renderer: &mut Renderer,
        frame: &Arc<GpuVideoFrame>,
        target: TextureId,
        how: &LayerDraw,
    ) -> bool {
        let (dw, dh) = (frame.display_size.0.max(1), frame.display_size.1.max(1));
        if self.bitmap.as_ref().is_none_or(|b| (b.width(), b.height()) != (dw, dh)) {
            self.bitmap = Some(ImageBitmap::new(dw, dh, ImageBitmapConfig::Argb8888, false, &ColorSpaces::Srgb));
        }
        let Some(bitmap) = self.bitmap.as_ref() else { return false };
        bitmap.show_video_frame(frame.clone());
        let (tw, th) = (target.width(), target.height());
        let r = renderer;
        r.set_video_target(how.video);
        r.device_mut().begin_frame();
        let into = match how.encoding {
            Some(_) => {
                if self.scratch.as_ref().is_none_or(|t| (t.width(), t.height()) != (tw, th)) {
                    self.scratch = r.device_mut().create_texture(
                        tw,
                        th,
                        Format::Rgba16f,
                        TextureUsage::SAMPLED | TextureUsage::RENDER_TARGET,
                    );
                }
                match self.scratch.as_ref() {
                    Some(t) => t.id(),
                    None => {
                        r.device_mut().end_frame(false);
                        r.end_frame();
                        return false;
                    }
                }
            }
            None => target,
        };
        r.begin_target(into, Some(ClearColor::new(0.0, 0.0, 0.0, 1.0)));
        let [x, y, w, h] = how.rect;
        let src = Rect::new(0.0, 0.0, dw as f32, dh as f32);
        r.draw_image(bitmap, src, Rect::new(x, y, x + w, y + h), 1.0, FilterQuality::Low);
        r.end_target();
        if let Some(encoding) = how.encoding {
            r.present_hdr(into, target, 0, encoding);
        }
        r.flush();
        r.device_mut().release_target(target);
        r.device_mut().end_frame(false);
        r.end_frame();
        r.device_mut().wait_idle();
        true
    }
}

impl Drop for LayerDrawer {
    fn drop(&mut self) {
        for (target, _) in std::mem::take(&mut self.imported) {
            self.forget(target);
        }
    }
}

/// What a decoder's thread asks of the drawer's.
enum Job {
    Draw { frame: Arc<GpuVideoFrame>, target: ExternalTarget, size: (i32, i32), format: Format, how: LayerDraw },
    Forget(ExternalTarget),
}

/// A [`LayerDrawer`] on a thread of its own (on the platform's GPU API: Vulkan), shared by the layers.
pub struct VideoLayerRenderer {
    jobs: std::sync::Mutex<mpsc::Sender<(Job, mpsc::SyncSender<bool>)>>,
}

impl VideoLayerRenderer {
    /// The drawer, its device made on its thread; none where there is no GPU to draw with (no Vulkan device).
    pub fn spawn() -> Option<VideoLayerRenderer> {
        let (tx, rx) = mpsc::channel::<(Job, mpsc::SyncSender<bool>)>();
        let (ready_tx, ready_rx) = mpsc::sync_channel(1);
        std::thread::Builder::new()
            .name("kompoz-video-layer".into())
            .spawn(move || {
                let drawer =
                    device::create(device::Backend::Vulkan, device::Surface::default()).ok().and_then(LayerDrawer::new);
                let ok = drawer.is_some();
                let _ = ready_tx.send(ok);
                let Some(mut drawer) = drawer else { return };
                while let Ok((job, done)) = rx.recv() {
                    let ok = match job {
                        Job::Draw { frame, target, size, format, how } => drawer
                            .import(target, size.0, size.1, format)
                            .is_some_and(|id| drawer.draw(&frame, id, &how)),
                        Job::Forget(target) => {
                            drawer.forget(target);
                            true
                        }
                    };
                    let _ = done.send(ok);
                }
            })
            .ok()?;
        ready_rx.recv().ok().filter(|&ok| ok)?;
        Some(VideoLayerRenderer { jobs: std::sync::Mutex::new(tx) })
    }

    fn ask(&self, job: Job) -> bool {
        let (done, wait) = mpsc::sync_channel(1);
        let sent = self.jobs.lock().unwrap_or_else(|e| e.into_inner()).send((job, done)).is_ok();
        sent && wait.recv().unwrap_or(false)
    }

    /// `frame` drawn into `target` (a buffer `size` px of `format`) as `how` says, once the GPU is done (the caller
    /// shows the buffer next); false where it can't be (the buffer can't be imported, the frame not drawn).
    pub fn draw(
        &self,
        frame: &Arc<GpuVideoFrame>,
        target: ExternalTarget,
        size: (i32, i32),
        format: Format,
        how: LayerDraw,
    ) -> bool {
        self.ask(Job::Draw { frame: frame.clone(), target, size, format, how })
    }

    /// A buffer let go of (before its owner frees it).
    pub fn forget(&self, target: ExternalTarget) {
        self.ask(Job::Forget(target));
    }
}
