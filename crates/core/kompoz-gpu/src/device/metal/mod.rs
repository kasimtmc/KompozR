//! The hardware layer on Metal (macOS, iOS), through objc2's bindings of
//! Metal and QuartzCore. Metal's clip space has y up ([`Device::clip_y_down`] false: the renderer's projection isn't
//! flipped) and its textures their top row first, as uploads and the renderer have them: nothing else is flipped.
//!
//! Each frame records into command buffers of one queue, in order: uploads, copies and mipmaps in blit encoders, each
//! pass in a render encoder (Metal tracks what each reads after what wrote it, so no barriers are put in); a readback
//! commits what is recorded and waits (Metal can), the frame going on in the next. Per-frame memory is shared buffers
//! the CPU writes, used again once the GPU is done with the frame ([`FRAMES_IN_FLIGHT`]). Shaders are compiled from
//! their MSL source (`cargo xtask shaders`' as committed: uniforms at buffer 0, instances at buffer 1, texture and
//! sampler i at index i, specialization constants as function constants 0, 1, …), without fast math (the same
//! arithmetic as the other backends). Pipelines are made on any thread ([`Device::pipeline_factory`]: Metal's device
//! is thread-safe) and kept between runs in a binary archive ([`pipeline`]).
//!
//! Validation: Metal's API validation layer is the process environment's `MTL_DEBUG_LAYER=1`, read when Metal makes
//! its first device; `KOMPOZ_GPU_VALIDATION=1` asks for it as it does on Vulkan, and counts what Metal reports to the
//! device itself (shaders that don't compile, command buffers that fail, with each encoder's status).
//!
//! The `unsafe` code of the Metal backend is here, each block saying why it holds: most is objc2's, whose methods
//! that index Metal's tables or read memory through pointers are unsafe.

#![allow(unsafe_code)]

mod frame;
mod pass;
mod pipeline;
mod texture;

pub use objc2_metal;
pub use objc2_quartz_core;

use self::frame::{FRAMES_IN_FLIGHT, Frame};
use self::pipeline::{Maker, PipelineCache};
use self::texture::Textures;
use crate::device::{
    Backend, BufferRef, ClearColor, Device, Format, GpuFrameTime, IRect, MAX_TEXTURES, Pipeline, PipelineDesc,
    PipelineFactory, PipelineId, RetiredQueue, Sampler, Surface, Texture, TextureId, TextureUsage, env_is_one, log,
};
use kompoz_graphics::external::ExternalImage;
use objc2::rc::{Retained, autoreleasepool};
use objc2::runtime::ProtocolObject;
use objc2_core_foundation::CFRetained;
use objc2_core_graphics::{CGColorSpace, kCGColorSpaceDisplayP3, kCGColorSpaceExtendedLinearSRGB, kCGColorSpaceSRGB};
use objc2_foundation::NSError;
use objc2_metal::{
    MTLBlitCommandEncoder, MTLCommandBuffer, MTLCommandQueue, MTLCreateSystemDefaultDevice, MTLDevice, MTLGPUFamily,
    MTLPixelFormat, MTLRenderCommandEncoder, MTLRenderPipelineState, MTLSamplerState,
};
use objc2_quartz_core::{CAMetalDrawable, CAMetalLayer, CATransaction};
use std::sync::Arc;
use std::sync::atomic::{AtomicU32, Ordering};

/// The Metal device.
pub struct MetalDevice {
    device: Retained<ProtocolObject<dyn MTLDevice>>,
    queue: Retained<ProtocolObject<dyn MTLCommandQueue>>,
    /// Makes the pipelines (here and on other threads) and keeps them.
    maker: Arc<Maker>,
    retired: Arc<RetiredQueue>,
    /// Errors Metal reported (from its threads too: command buffers' completion handlers count into it).
    errors: Arc<AtomicU32>,
    /// Command buffers made with each encoder's status in their errors (`KOMPOZ_GPU_VALIDATION=1`).
    validating: bool,

    /// The layer presented to (none: drawing only into textures), and the drawable's size it was last given.
    layer: Option<Retained<CAMetalLayer>>,
    layer_size: (i32, i32),
    /// (stage 17 V7) Textures over decoders' IOSurfaces made this frame (let go of at its end).
    video_textures: Vec<TextureId>,
    /// (stage 17 V7) The layer is in EDR (extended linear sRGB, half floats): HDR content shown past SDR white.
    hdr: Option<crate::device::HdrEncoding>,
    drawable_size: Option<Box<dyn Fn() -> (i32, i32) + Send>>,
    /// This frame's drawable, and its texture's id (a slot of `textures` for the frame).
    drawable: Option<Retained<ProtocolObject<dyn CAMetalDrawable>>>,
    window: Option<TextureId>,

    textures: Textures,
    samplers: Vec<(Sampler, Retained<ProtocolObject<dyn MTLSamplerState>>)>,
    /// The pipelines clearing part of a target, by its format.
    clears: Vec<(Format, Retained<ProtocolObject<dyn MTLRenderPipelineState>>)>,

    frames: [Frame; FRAMES_IN_FLIGHT],
    frame_index: usize,
    in_frame: bool,
    /// The command buffer recording, whether anything is in it yet, and (timed) the pass, copy or mipmaps it holds.
    commands: Option<Retained<ProtocolObject<dyn MTLCommandBuffer>>>,
    recorded: bool,
    label: Option<String>,
    blit: Option<Retained<ProtocolObject<dyn MTLBlitCommandEncoder>>>,
    pass: Option<Retained<ProtocolObject<dyn MTLRenderCommandEncoder>>>,
    timing: bool,
    timed: Vec<GpuFrameTime>,

    /// The pass's target, where it draws (scissors stay within it), and whether its scissor holds nothing (Metal takes
    /// no empty scissor: nothing is drawn instead).
    target: Option<TextureId>,
    pass_area: IRect,
    scissor_empty: bool,
    bound: [(Option<TextureId>, Sampler); MAX_TEXTURES],
}

/// An `NSError`'s description, for messages.
fn describe(error: Option<&NSError>) -> String {
    error.map_or_else(|| "?".to_string(), |e| e.localizedDescription().to_string())
}

/// Metal's pixel format for a texture's.
fn mtl_format(format: Format) -> MTLPixelFormat {
    match format {
        Format::Rgba8 => MTLPixelFormat::RGBA8Unorm,
        Format::Bgra8 => MTLPixelFormat::BGRA8Unorm,
        Format::R16f => MTLPixelFormat::R16Float,
        Format::Rgba32f => MTLPixelFormat::RGBA32Float,
        Format::Rgba16f => MTLPixelFormat::RGBA16Float,
        Format::R8 => MTLPixelFormat::R8Unorm,
        Format::Rg8 => MTLPixelFormat::RG8Unorm,
        Format::R16 => MTLPixelFormat::R16Unorm,
        Format::Rg16 => MTLPixelFormat::RG16Unorm,
        Format::Rgb10a2 => MTLPixelFormat::RGB10A2Unorm,
    }
}

impl MetalDevice {
    /// A device presenting to `surface`'s layer (or drawing only into textures without one); why not if this system
    /// has no Metal device. `KOMPOZ_GPU_DEVICE=<part of a name>` picks the GPU (on macOS, where there may be several).
    pub fn new(surface: Surface) -> Result<MetalDevice, String> {
        let Surface { metal, drawable_size, pipeline_cache, transparent, .. } = surface;
        autoreleasepool(|_| {
            let validating = env_is_one("KOMPOZ_GPU_VALIDATION");
            if validating && !env_is_one("MTL_DEBUG_LAYER") {
                // (Set by the process's environment: Metal reads it once, as it makes its first device, and this
                // process's environment can't be changed safely while other threads may read it.)
                log("kompoz: GPU: Metal's validation layer is on with MTL_DEBUG_LAYER=1 in the environment");
            }
            let device = Self::pick_device().ok_or("no Metal device")?;
            let queue = device.newCommandQueue().ok_or("Metal: no command queue")?;
            let layer = metal.map(|surface| {
                // SAFETY: the platform hands a `CAMetalLayer *` it keeps alive for as long as the device lives
                // (MetalSurface); retained here as well.
                let layer = unsafe { Retained::retain(surface.layer.as_ptr().cast::<CAMetalLayer>()) }
                    .expect("MetalSurface's layer isn't null");
                in_transaction(|| {
                    layer.setDevice(Some(&device));
                    layer.setPixelFormat(MTLPixelFormat::BGRA8Unorm);
                    layer.setColorspace(output_color_space(None).as_deref());
                    // (The renderer copies from it: blend modes read what is below.)
                    layer.setFramebufferOnly(false);
                    // A transparent window's: composited with its (premultiplied) alpha.
                    layer.setOpaque(!transparent);
                });
                layer
            });
            let errors = Arc::new(AtomicU32::new(0));
            let retired = Arc::new(RetiredQueue::default());
            let cache = pipeline_cache.and_then(|file| PipelineCache::open(&device, file));
            let maker = Arc::new(Maker::new(device.clone(), cache, errors.clone(), retired.clone()));
            log(&format!("kompoz: GPU: Metal on {}", device.name()));
            Ok(MetalDevice {
                device,
                queue,
                maker,
                retired,
                errors,
                validating,
                layer,
                layer_size: (0, 0),
                hdr: None,
                video_textures: Vec::new(),
                drawable_size,
                drawable: None,
                window: None,
                textures: Textures::default(),
                samplers: Vec::new(),
                clears: Vec::new(),
                frames: Default::default(),
                frame_index: 0,
                in_frame: false,
                commands: None,
                recorded: false,
                label: None,
                blit: None,
                pass: None,
                timing: false,
                timed: Vec::new(),
                target: None,
                pass_area: IRect::default(),
                scissor_empty: false,
                bound: [(None, Sampler::default()); MAX_TEXTURES],
            })
        })
    }

    /// The GPU `KOMPOZ_GPU_DEVICE` names (part of its name), else the system's default one.
    fn pick_device() -> Option<Retained<ProtocolObject<dyn MTLDevice>>> {
        #[cfg(target_os = "macos")]
        if let Some(wanted) = kompoz_runtime::environment::var("KOMPOZ_GPU_DEVICE").filter(|w| !w.is_empty()) {
            let all = objc2_metal::MTLCopyAllDevices();
            if let Some(device) = all.iter().find(|d| d.name().to_string().contains(&wanted)) {
                return Some(device);
            }
        }
        MTLCreateSystemDefaultDevice()
    }

    /// What records outside passes (uploads, copies, mipmaps, readbacks, a pass's start) needs: a frame begun and no
    /// pass going.
    fn expect_outside_passes(&self, call: &str) {
        assert!(self.in_frame && self.target.is_none(), "Device::{call} needs a frame begun and no pass going");
    }

    /// What records in a pass needs: a pass begun.
    fn expect_pass(&self, call: &str) {
        assert!(self.target.is_some(), "Device::{call} needs a pass begun");
    }

    /// The render encoder of the pass going.
    fn encoder(&self) -> &ProtocolObject<dyn MTLRenderCommandEncoder> {
        self.pass.as_deref().expect("a pass begun")
    }
}

impl Drop for MetalDevice {
    fn drop(&mut self) {
        // (Their completion handlers count into this, and what they use goes with it.)
        autoreleasepool(|_| {
            if self.in_frame {
                self.end_frame(false);
            }
            self.wait_idle();
            // (Pipelines made on other threads after the last frame kept too.)
            self.maker.keep_pipelines();
        });
    }
}

impl Device for MetalDevice {
    fn backend(&self) -> Backend {
        Backend::Metal
    }

    fn device_name(&self) -> String {
        self.device.name().to_string()
    }

    fn max_texture_dimension(&self) -> i32 {
        // (Metal's feature set tables: 16384 from the Apple3 family (A9) on and on every Mac GPU Metal 3 runs on;
        // 8192 before.)
        let big = self.device.supportsFamily(MTLGPUFamily::Apple3) || self.device.supportsFamily(MTLGPUFamily::Mac2);
        if big { 16384 } else { 8192 }
    }

    fn validation_errors(&self) -> u32 {
        self.errors.load(Ordering::Relaxed)
    }

    fn clip_y_down(&self) -> bool {
        false
    }

    fn create_texture(&mut self, width: i32, height: i32, format: Format, usage: TextureUsage) -> Option<Texture> {
        let id = autoreleasepool(|_| self.make_texture(width, height, format, usage))?;
        Some(Texture::new(id, self.retired.clone()))
    }

    fn create_pipeline(&mut self, desc: &PipelineDesc<'_>) -> Option<Pipeline> {
        self.maker.make(desc)
    }

    /// (Metal's device makes pipelines on any thread.)
    fn pipeline_factory(&self) -> Option<Arc<dyn PipelineFactory>> {
        Some(self.maker.clone())
    }

    fn swapchain_format(&self) -> Format {
        if self.hdr.is_some_and(|e| e.is_hdr()) { Format::Rgba16f } else { Format::Bgra8 }
    }

    fn hdr_encodings(&self) -> crate::device::HdrEncodings {
        // (EDR: a layer of half floats in extended linear sRGB — 1.0 SDR white, past it what the display's headroom
        // shows —, on every Mac since 10.15: the display's headroom is the platform's to tell.)
        if self.layer.is_some() { vec![crate::device::HdrEncoding::ExtendedLinear] } else { Vec::new() }
    }

    fn shows_display_p3(&self) -> bool {
        self.layer.is_some()
    }

    fn set_hdr_output(
        &mut self,
        encoding: Option<crate::device::HdrEncoding>,
        _metadata: Option<kompoz_graphics::colorimetry::HdrMetadata>,
    ) -> bool {
        use crate::device::HdrEncoding;
        let Some(layer) = &self.layer else { return encoding.is_none() };
        if encoding.is_some_and(|e| !matches!(e, HdrEncoding::ExtendedLinear | HdrEncoding::DisplayP3)) {
            return false;
        }
        if encoding == self.hdr {
            return true;
        }
        let edr = encoding == Some(HdrEncoding::ExtendedLinear);
        let space = output_color_space(encoding);
        in_transaction(|| {
            layer.setPixelFormat(if edr { MTLPixelFormat::RGBA16Float } else { MTLPixelFormat::BGRA8Unorm });
            layer.setColorspace(space.as_deref());
            layer.setWantsExtendedDynamicRangeContent(edr);
        });
        self.hdr = encoding;
        true
    }

    fn hdr_output(&self) -> Option<crate::device::HdrEncoding> {
        self.hdr
    }

    fn begin_frame(&mut self) {
        autoreleasepool(|_| self.start_frame());
    }

    fn swapchain_texture(&mut self) -> Option<TextureId> {
        autoreleasepool(|_| self.acquire())
    }

    fn write_frame_data(&mut self, data: &[u8], alignment: usize) -> Option<BufferRef> {
        // (Outside frames the frame's memory may still be the GPU's.)
        assert!(self.in_frame, "Device::write_frame_data needs a frame begun");
        autoreleasepool(|_| self.write_data(data, alignment))
    }

    fn upload(&mut self, texture: TextureId, region: IRect, pixels: &[u8], row_bytes: usize) {
        self.expect_outside_passes("upload");
        autoreleasepool(|_| self.upload_texels(texture, region, pixels, row_bytes));
    }

    fn begin_pass(&mut self, target: TextureId, clear: Option<ClearColor>, reads: &[TextureId], area: Option<IRect>) {
        self.expect_outside_passes("begin_pass");
        // (Metal tracks what a pass reads after what wrote it: `reads` needs nothing more here.)
        let _ = reads;
        autoreleasepool(|_| self.start_pass(target, clear, area));
    }

    fn set_pipeline(&mut self, pipeline: PipelineId) {
        self.expect_pass("set_pipeline");
        if let Some(state) = self.maker.pipeline_state(pipeline) {
            self.encoder().setRenderPipelineState(&state);
        }
    }

    fn set_scissor(&mut self, rect: IRect) {
        self.expect_pass("set_scissor");
        self.set_pass_scissor(rect);
    }

    fn set_uniforms(&mut self, data: &[u8]) {
        self.expect_pass("set_uniforms");
        self.push_uniforms(data);
    }

    fn set_texture(&mut self, slot: usize, texture: TextureId, sampler: Sampler) {
        self.expect_pass("set_texture");
        autoreleasepool(|_| self.bind_texture(slot, texture, sampler));
    }

    fn draw(&mut self, instances: Option<BufferRef>, vertex_count: u32, instance_count: u32) {
        self.expect_pass("draw");
        self.draw_instances(instances, vertex_count, instance_count);
    }

    fn end_pass(&mut self) {
        self.expect_pass("end_pass");
        autoreleasepool(|_| self.finish_pass());
    }

    fn generate_mipmaps(&mut self, texture: TextureId) {
        self.expect_outside_passes("generate_mipmaps");
        autoreleasepool(|_| self.make_mipmaps(texture));
    }

    fn discard(&mut self, texture: TextureId) {
        if let Some(t) = self.textures.get_mut(texture) {
            t.discarded = true;
        }
    }

    fn import_external(&mut self, frame: &ExternalImage<'_>) -> Option<Vec<TextureId>> {
        use kompoz_graphics::external::{ExternalBuffer as VideoBuffer, PlanarFormat as P};
        let VideoBuffer::IoSurface { surface } = frame.buffer else { return None };
        // SAFETY: the frame holds the IOSurface (its CVPixelBuffer retained) for as long as it lives, and the
        // renderer keeps the frame until the GPU is done with what it sampled.
        let surface: &objc2_io_surface::IOSurfaceRef =
            unsafe { &*(surface.0 as *const objc2_io_surface::IOSurfaceRef) };
        // (Each plane a texture over the surface's own memory: R8 / RG8 luma and chroma, 16 bits for 10-bit
        // ones — x420's values in their high bits —, RGB as it is.)
        let planes: &[(MTLPixelFormat, Format)] = match frame.format {
            P::Nv12 => &[(MTLPixelFormat::R8Unorm, Format::R8), (MTLPixelFormat::RG8Unorm, Format::Rg8)],
            P::P010 | P::P012 | P::P016 => {
                &[(MTLPixelFormat::R16Unorm, Format::R16), (MTLPixelFormat::RG16Unorm, Format::Rg16)]
            }
            P::I420 => &[(MTLPixelFormat::R8Unorm, Format::R8); 3],
            P::I010 => &[(MTLPixelFormat::R16Unorm, Format::R16); 3],
            P::Bgra8 => &[(MTLPixelFormat::BGRA8Unorm, Format::Bgra8)],
            P::Rgba8 => &[(MTLPixelFormat::RGBA8Unorm, Format::Rgba8)],
            P::Rgb10a2 => &[(MTLPixelFormat::RGB10A2Unorm, Format::Rgb10a2)],
            P::Rgba16f => &[(MTLPixelFormat::RGBA16Float, Format::Rgba16f)],
            // (software decoders' layouts, in memory: never IOSurfaces)
            _ => return None,
        };
        let mut ids = Vec::new();
        for (i, &(pixel_format, format)) in planes.iter().enumerate() {
            let (w, h) = frame.format.plane_size(i, frame.width, frame.height);
            // SAFETY: a plain descriptor; the texture made over plane `i` of the surface, at the plane's size.
            let texture = unsafe {
                let desc = objc2_metal::MTLTextureDescriptor::texture2DDescriptorWithPixelFormat_width_height_mipmapped(
                    pixel_format,
                    w as usize,
                    h as usize,
                    false,
                );
                desc.setUsage(objc2_metal::MTLTextureUsage::ShaderRead);
                self.device.newTextureWithDescriptor_iosurface_plane(&desc, surface, i)
            };
            let Some(texture) = texture else {
                log(&format!("kompoz: video: an IOSurface {:?} plane {i} can't be a texture", frame.format));
                return None;
            };
            let id = self.textures.insert(texture, format);
            self.video_textures.push(id);
            ids.push(id);
        }
        Some(ids)
    }

    fn keep_until_done(&mut self, object: Box<dyn std::any::Any>) {
        self.frames[self.frame_index].kept.push(object);
    }

    fn copy_texture(&mut self, source: TextureId, region: IRect, destination: TextureId, x: i32, y: i32) {
        self.expect_outside_passes("copy_texture");
        autoreleasepool(|_| self.copy_texels(source, region, destination, x, y));
    }

    fn read_pixels(&mut self, texture: TextureId, region: IRect) -> Vec<u8> {
        self.expect_outside_passes("read_pixels");
        autoreleasepool(|_| self.read_texels(texture, region))
    }

    fn end_frame(&mut self, present: bool) {
        if !self.in_frame {
            return;
        }
        self.expect_outside_passes("end_frame");
        autoreleasepool(|_| self.finish_frame(present));
    }

    fn set_gpu_timing(&mut self, on: bool) -> bool {
        // (Command buffers' GPU start and end times: each pass, copy and mipmap chain of a timed frame is recorded
        // into a command buffer of its own, and timed by it.)
        self.timing = on;
        true
    }

    fn take_gpu_times(&mut self) -> Vec<GpuFrameTime> {
        std::mem::take(&mut self.timed)
    }

    fn wait_idle(&mut self) {
        for frame in &mut self.frames {
            if let Some(submitted) = &frame.submitted {
                submitted.waitUntilCompleted();
            }
        }
    }
}

/// The color space the layer's pixels are in with `encoding` (`None`: SDR's sRGB). Always told: without one the system
/// doesn't match colors, and sRGB ones are too saturated on a Display P3 screen, changing as the output does.
fn output_color_space(encoding: Option<crate::device::HdrEncoding>) -> Option<CFRetained<CGColorSpace>> {
    // SAFETY: constants of CoreGraphics' (CFStrings it owns).
    let name = unsafe {
        match encoding {
            None => kCGColorSpaceSRGB,
            Some(crate::device::HdrEncoding::DisplayP3) => kCGColorSpaceDisplayP3,
            Some(_) => kCGColorSpaceExtendedLinearSRGB,
        }
    };
    CGColorSpace::with_name(Some(name))
}

/// The layer's properties changed in a transaction of this thread's own, committed at once: the device is on the
/// render thread, which has no run loop to commit Core Animation's implicit one (changes left in it would show late,
/// with a warning as the thread ends); its actions off (a drawable size doesn't animate).
pub(super) fn in_transaction(change: impl FnOnce()) {
    CATransaction::begin();
    CATransaction::setDisableActions(true);
    change();
    CATransaction::commit();
}

// SAFETY: the layer is only a pointer handed on: the device made from it (on the render thread) uses it from there
// alone — what a CAMetalLayer allows from any thread (its drawables taken and presented, its properties set inside a
// transaction of that thread's: `in_transaction`) —, and the platform keeps it alive until that device is gone.
unsafe impl Send for crate::device::MetalSurface {}
