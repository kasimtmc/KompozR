//! The OpenGL ES 3.0 / WebGL 2 device: kompoz-gpu's [`Device`] on [`Gl`].
//!
//! How it maps the device layer onto GL:
//! - Textures are immutable 2D textures (`glTexStorage2D`), each drawn into through a framebuffer of its own (made
//!   as it is first drawn into or read). Their rows are kept top first, as the other backends' are: clip space's y
//!   goes down ([`Device::clip_y_down`]), so row 0 — GL's bottom — holds the top; scissors and reads take the rows
//!   as they are. `Bgra8` is stored as RGBA8 (its texels come and go as RGBA8 everywhere).
//! - The window is drawn into a texture of the drawable's size (the swapchain's), blitted upside down into the
//!   default framebuffer as the frame ends (its alpha set to 1 unless the window shows what is behind it then: a
//!   transparent window, a native layer under it), then shown
//!   (`eglSwapBuffers`; the web shows the canvas's drawing buffer when the page's task ends).
//! - The frame's instance data and uniforms go into two buffers of the frame's (three frames in flight, each
//!   waiting for its fence before it is used again natively), uploaded before each draw that reads what was not yet.
//!   Uniforms are bound to the one uniform block's binding 0 (`glBindBufferRange`).
//! - A pipeline is a program (the GLSL ES of both stages, with its specialization constants defined:
//!   `SPIRV_CROSS_CONSTANT_ID_<n>`; shared by the pipelines of the same shaders and constants), a vertex array of
//!   its instance attributes (each instance's: divisor 1), and its blend state. The shaders' samplers are bound to
//!   the units of their slots as the program is made; slot 0's count of mip levels is a uniform
//!   (`kz_texture0_levels`, GLSL ES has no `textureQueryLevels`).
//! - Samplers are sampler objects, one per [`Sampler`].
//!
//! What it can't: HDR (no extended color space for EGL's windows here, nor WebGL's), importing another API's buffers
//! (no zero-copy video: decoded frames are uploaded), timing the GPU's work, making pipelines on another thread.
//! `R16`/`Rg16` where the driver has `EXT_texture_norm16`; float targets (`R16f`, `Rgba16f`) where it can draw into
//! them (`EXT_color_buffer_float`, `EXT_color_buffer_half_float`, or OpenGL ES 3.2).

use std::collections::HashMap;
use std::sync::Arc;

use kompoz_gpu::device::{
    Backend, BlendFactor, BlendOp, BufferRef, ClearColor, Device, Filter, Format, GlesSurface, IRect, MAX_TEXTURES,
    MAX_UNIFORMS, Pipeline, PipelineDesc, PipelineId, Retired, RetiredQueue, Sampler, Surface, Texture, TextureId,
    TextureUsage, VertexFormat, Wrap,
};

use crate::gl::{self, Gl};

/// Frames recorded ahead of the GPU (each frame's buffers used again after the fence of its last use).
const FRAMES_IN_FLIGHT: usize = 3;
/// The uniforms bound for each draw: the most a pipeline has (the shaders' blocks are no larger).
const UNIFORM_RANGE: usize = MAX_UNIFORMS;

/// Where the window is, as this target presents.
#[cfg(not(target_family = "wasm"))]
type Window = crate::egl::Egl;
#[cfg(target_family = "wasm")]
type Window = Canvas;

/// The web's canvas (or none: an `OffscreenCanvas` drawing only into textures).
#[cfg(target_family = "wasm")]
pub(crate) struct Canvas {
    present: bool,
    size: (i32, i32),
}

/// A texture of the device's.
struct Tex {
    name: u32,
    /// Its framebuffer (0 until it is drawn into or read).
    framebuffer: u32,
    format: Format,
    levels: i32,
}

/// A texture's slot: its generation (a dropped texture's id never names the next one there).
#[derive(Default)]
struct Slot {
    generation: u32,
    texture: Option<Tex>,
}

/// A linked program of a pipeline's shaders and constants.
struct Program {
    name: u32,
    /// `kz_texture0_levels` (-1: the program has none).
    levels: i32,
}

/// A pipeline: its program (the device's), its instances' vertex array, how it blends.
struct Pipe {
    program: u32,
    levels: i32,
    vertex_array: u32,
    attributes: Vec<(u32, VertexFormat, u32)>,
    stride: u32,
    textures: usize,
    texel_textures: u8,
    blend: Option<([u32; 4], u32, u32)>,
}

/// A frame's buffers, its fence, what it keeps until the GPU is done.
#[derive(Default)]
struct Frame {
    fence: usize,
    data: u32,
    data_capacity: usize,
    uniforms: u32,
    uniforms_capacity: usize,
    kept: Vec<Box<dyn std::any::Any>>,
}

/// The pass being recorded.
struct Pass {
    width: i32,
    height: i32,
    /// Where it draws (its scissors stay within it).
    area: IRect,
    pipeline: Option<PipelineId>,
    uniforms: Option<usize>,
    textures: [Option<(TextureId, Sampler)>; MAX_TEXTURES],
}

pub(crate) struct GlesDevice {
    gl: Gl,
    window: Window,
    retired: Arc<RetiredQueue>,
    slots: Vec<Slot>,
    free: Vec<u32>,
    pipelines: HashMap<u64, Pipe>,
    next_pipeline: u64,
    programs: HashMap<(usize, usize, Vec<i32>), Program>,
    samplers: HashMap<Sampler, u32>,
    frames: Vec<Frame>,
    frame: usize,
    /// The frame's instance data and uniforms, and how much of each is in the frame's buffers.
    data: Vec<u8>,
    data_uploaded: usize,
    uniforms: Vec<u8>,
    uniforms_uploaded: usize,
    uniform_alignment: usize,
    pass: Option<Pass>,
    /// The swapchain's texture (the window drawn into it) and whether this frame asked for it.
    swapchain: Option<TextureId>,
    presenting: bool,
    drawable_size: Option<Box<dyn Fn() -> (i32, i32) + Send>>,
    /// The window shows what is behind it (its frames' alpha presented): for good, or as the surface says now
    /// ([`GlesSurface::transparent`]: a native layer under a Wayland window, Android's translucent view).
    transparent: bool,
    transparent_now: Option<Box<dyn Fn() -> bool + Send>>,
    validation: bool,
    errors: u32,
    max_texture: i32,
    float_targets: bool,
    norm16: bool,
    name: String,
}

/// Whether an OpenGL ES renderer (its `GL_RENDERER`) draws on the CPU: Mesa's llvmpipe, softpipe and swrast (and
/// zink on lavapipe, which names llvmpipe), Google's SwiftShader, the systems' software renderers.
pub(crate) fn on_the_cpu(renderer: &str) -> bool {
    let renderer = renderer.to_ascii_lowercase();
    ["llvmpipe", "softpipe", "swrast", "swiftshader", "software rasterizer", "software renderer", "basic render driver"]
        .iter()
        .any(|name| renderer.contains(name))
}

impl GlesDevice {
    /// A device presenting to `surface`'s window or canvas (none: drawing only into textures); (stage 20) none on a
    /// renderer on the CPU where the surface takes a GPU's only (`Surface::gpu_only`: Linux's automatic order, Vulkan
    /// on lavapipe tried before OpenGL ES on llvmpipe).
    pub(crate) fn new(surface: Surface) -> Result<GlesDevice, String> {
        let Surface { mut gles, drawable_size, transparent, gpu_only, .. } = surface;
        let transparent_now = gles.as_mut().and_then(|g| g.transparent.take());
        let (gl, window) = open(gles)?;
        let version = gl.get_string(gl::VERSION);
        let renderer = gl.get_string(gl::RENDERER);
        if gpu_only && on_the_cpu(&renderer) {
            return Err(format!("{renderer} draws on the CPU: a GPU's only here (Vulkan's lavapipe goes first)"));
        }
        // (ES 3.2 draws into float textures without an extension.)
        let es32 = version.contains("OpenGL ES 3.2") || version.contains("OpenGL ES 3.3");
        let float_targets =
            gl.enable_extension("EXT_color_buffer_float") | gl.enable_extension("EXT_color_buffer_half_float") | es32;
        // (Blending into float targets: WebGL asks for it; OpenGL ES has it with them.)
        gl.enable_extension("EXT_float_blend");
        let norm16 = gl.enable_extension("EXT_texture_norm16");
        let max_texture = gl.get_integer(gl::MAX_TEXTURE_SIZE).max(2048);
        let uniform_alignment =
            (gl.get_integer(gl::UNIFORM_BUFFER_OFFSET_ALIGNMENT).max(16) as usize).next_power_of_two();
        gl.pixel_store(gl::UNPACK_ALIGNMENT, 1);
        gl.pixel_store(gl::PACK_ALIGNMENT, 1);
        for cap in [gl::DEPTH_TEST, gl::STENCIL_TEST, gl::CULL_FACE, gl::DITHER] {
            gl.disable(cap);
        }
        let validation = kompoz_gpu::device::env_is_one("KOMPOZ_GPU_VALIDATION");
        let name = format!("{renderer} ({version})");
        let frames = (0..FRAMES_IN_FLIGHT).map(|_| Frame::default()).collect();
        Ok(GlesDevice {
            gl,
            window,
            retired: Arc::new(RetiredQueue::default()),
            slots: vec![Slot::default()],
            free: Vec::new(),
            pipelines: HashMap::new(),
            next_pipeline: 1,
            programs: HashMap::new(),
            samplers: HashMap::new(),
            frames,
            frame: 0,
            data: Vec::new(),
            data_uploaded: 0,
            uniforms: Vec::new(),
            uniforms_uploaded: 0,
            uniform_alignment,
            pass: None,
            swapchain: None,
            presenting: false,
            drawable_size,
            transparent,
            transparent_now,
            validation,
            errors: 0,
            max_texture,
            float_targets,
            norm16,
            name,
        })
    }

    fn texture(&self, id: TextureId) -> Option<&Tex> {
        let slot = self.slots.get(id.slot() as usize)?;
        if slot.generation != id.generation() {
            return None;
        }
        slot.texture.as_ref()
    }

    /// The texture's framebuffer (made the first time), bound to `target`; none for a texture let go of, or one GL
    /// can't draw into.
    fn bind_framebuffer(&mut self, id: TextureId, target: u32) -> bool {
        let Some(slot) = self.slots.get_mut(id.slot() as usize).filter(|s| s.generation == id.generation()) else {
            return false;
        };
        let Some(texture) = slot.texture.as_mut() else { return false };
        if texture.framebuffer == 0 {
            texture.framebuffer = self.gl.create_framebuffer();
            self.gl.bind_framebuffer(target, texture.framebuffer);
            self.gl.framebuffer_texture_2d(target, gl::COLOR_ATTACHMENT0, texture.name, 0);
            let status = self.gl.check_framebuffer_status(target);
            if status != gl::FRAMEBUFFER_COMPLETE {
                kompoz_gpu::device::log(&format!(
                    "OpenGL ES: a {:?} texture's framebuffer is incomplete ({status:#x})",
                    texture.format
                ));
            }
        }
        self.gl.bind_framebuffer(target, texture.framebuffer);
        true
    }

    /// A slot for a texture (a free one, else a new one).
    fn add_texture(&mut self, texture: Tex, width: i32, height: i32) -> TextureId {
        let format = texture.format;
        let slot = self.free.pop().unwrap_or_else(|| {
            self.slots.push(Slot::default());
            (self.slots.len() - 1) as u32
        });
        let entry = &mut self.slots[slot as usize];
        entry.texture = Some(texture);
        TextureId::new(slot, entry.generation, width, height, format)
    }

    fn delete_texture(&mut self, id: TextureId) {
        let Some(slot) = self.slots.get_mut(id.slot() as usize).filter(|s| s.generation == id.generation()) else {
            return;
        };
        if let Some(texture) = slot.texture.take() {
            if texture.framebuffer != 0 {
                self.gl.delete_framebuffer(texture.framebuffer);
            }
            self.gl.delete_texture(texture.name);
            slot.generation = slot.generation.wrapping_add(1);
            self.free.push(id.slot());
        }
    }

    /// A texture of GL's (its storage, no texels yet).
    fn make_texture(&mut self, width: i32, height: i32, format: Format, levels: i32) -> Option<Tex> {
        let (internal, _, _) = formats(format);
        let name = self.gl.create_texture();
        if name == 0 {
            return None;
        }
        self.gl.active_texture(0);
        self.gl.bind_texture(gl::TEXTURE_2D, name);
        self.gl.tex_storage_2d(gl::TEXTURE_2D, levels, internal, width, height);
        Some(Tex { name, framebuffer: 0, format, levels })
    }

    /// The sampler object for `sampler` (made the first time).
    fn sampler(&mut self, sampler: Sampler) -> u32 {
        if let Some(&name) = self.samplers.get(&sampler) {
            return name;
        }
        let name = self.gl.create_sampler();
        // (The nearer level's texels alone, as the other backends sample: not two levels blended.)
        let (min, mag) = match (sampler.filter, sampler.mipmaps) {
            (Filter::Linear, true) => (gl::LINEAR_MIPMAP_NEAREST, gl::LINEAR),
            (Filter::Linear, false) => (gl::LINEAR, gl::LINEAR),
            (Filter::Nearest, true) => (gl::NEAREST_MIPMAP_NEAREST, gl::NEAREST),
            (Filter::Nearest, false) => (gl::NEAREST, gl::NEAREST),
        };
        let wrap = |w: Wrap| match w {
            Wrap::Clamp => gl::CLAMP_TO_EDGE,
            Wrap::Repeat => gl::REPEAT,
            Wrap::Mirror => gl::MIRRORED_REPEAT,
        } as i32;
        self.gl.sampler_parameter(name, gl::TEXTURE_MIN_FILTER, min as i32);
        self.gl.sampler_parameter(name, gl::TEXTURE_MAG_FILTER, mag as i32);
        self.gl.sampler_parameter(name, gl::TEXTURE_WRAP_S, wrap(sampler.wrap_u));
        self.gl.sampler_parameter(name, gl::TEXTURE_WRAP_T, wrap(sampler.wrap_v));
        self.samplers.insert(sampler, name);
        name
    }

    /// The program of these shaders and constants (linked the first time).
    fn program(&mut self, desc: &PipelineDesc<'_>) -> Option<(u32, i32)> {
        let key = (desc.vertex.glsl.as_ptr() as usize, desc.fragment.glsl.as_ptr() as usize, desc.constants.clone());
        if let Some(p) = self.programs.get(&key) {
            return Some((p.name, p.levels));
        }
        if desc.vertex.glsl.is_empty() || desc.fragment.glsl.is_empty() {
            kompoz_gpu::device::log(
                "OpenGL ES: a pipeline's shaders have no GLSL ES (kompoz-gpu without its `gles` feature)",
            );
            return None;
        }
        let defines: String = desc
            .constants
            .iter()
            .enumerate()
            .map(|(i, v)| format!("#define SPIRV_CROSS_CONSTANT_ID_{i} {v}\n"))
            .collect();
        let vertex = self.compile(gl::VERTEX_SHADER, desc.vertex.glsl, &defines)?;
        let Some(fragment) = self.compile(gl::FRAGMENT_SHADER, desc.fragment.glsl, &defines) else {
            self.gl.delete_shader(vertex);
            return None;
        };
        let linked = self.gl.link_program(vertex, fragment);
        self.gl.delete_shader(vertex);
        self.gl.delete_shader(fragment);
        let name = match linked {
            Ok(name) => name,
            Err(log) => {
                kompoz_gpu::device::log(&format!("OpenGL ES: a program didn't link: {log}"));
                self.errors += 1;
                return None;
            }
        };
        // Its uniforms at binding 0, its samplers at their slots' units.
        for index in 0..self.gl.uniform_blocks(name) {
            self.gl.uniform_block_binding(name, index, 0);
        }
        self.gl.use_program(name);
        for slot in 0..MAX_TEXTURES {
            let location = self.gl.uniform_location(name, &format!("kz_texture{slot}"));
            if location != -1 {
                self.gl.uniform_1i(location, slot as i32);
                self.gl.release_location(location);
            }
        }
        let levels = self.gl.uniform_location(name, "kz_texture0_levels");
        self.programs.insert(key, Program { name, levels });
        Some((name, levels))
    }

    /// A shader of `source` with `defines` after its `#version` line.
    fn compile(&mut self, ty: u32, source: &str, defines: &str) -> Option<u32> {
        let (version, rest) = source.split_once('\n').unwrap_or((source, ""));
        let full = format!("{version}\n{defines}{rest}");
        match self.gl.compile_shader(ty, &full) {
            Ok(shader) => Some(shader),
            Err(log) => {
                let stage = if ty == gl::VERTEX_SHADER { "vertex" } else { "fragment" };
                kompoz_gpu::device::log(&format!("OpenGL ES: a {stage} shader didn't compile: {log}"));
                self.errors += 1;
                None
            }
        }
    }

    /// The frame's data and uniforms written so far into its buffers (before a draw reads them).
    fn upload_frame_data(&mut self) {
        let frame = &mut self.frames[self.frame % FRAMES_IN_FLIGHT];
        for (bytes, uploaded, buffer, capacity, target) in [
            (&self.data, &mut self.data_uploaded, &mut frame.data, &mut frame.data_capacity, gl::ARRAY_BUFFER),
            (
                &self.uniforms,
                &mut self.uniforms_uploaded,
                &mut frame.uniforms,
                &mut frame.uniforms_capacity,
                gl::UNIFORM_BUFFER,
            ),
        ] {
            if bytes.len() <= *uploaded {
                continue;
            }
            if *buffer == 0 {
                *buffer = self.gl.create_buffer();
            }
            self.gl.bind_buffer(target, *buffer);
            if bytes.len() > *capacity {
                // (Bigger: new storage — the draws before keep the old — with all of the frame's so far.)
                *capacity = bytes.len().next_power_of_two().max(64 * 1024);
                self.gl.buffer_data(target, *capacity, gl::DYNAMIC_DRAW);
                *uploaded = 0;
            }
            self.gl.buffer_sub_data(target, *uploaded, &bytes[*uploaded..]);
            *uploaded = bytes.len();
        }
    }

    fn end_pass_now(&mut self) {
        if self.pass.take().is_some() {
            self.gl.bind_vertex_array(0);
        }
    }

    /// Whether the window shows what is behind it now: a transparent window, or one the surface says does (a native
    /// layer under it), or (the web) a canvas with a native layer under it. Its frame's alpha presented then
    /// (premultiplied), else made 1.
    fn transparent_now(&self) -> bool {
        self.transparent || self.transparent_now.as_ref().is_some_and(|now| now()) || layered(&self.gl)
    }

    /// GL's errors since the last look, counted and logged (with `KOMPOZ_GPU_VALIDATION=1`).
    fn check_errors(&mut self, at: &str) {
        if !self.validation {
            return;
        }
        for _ in 0..8 {
            let error = self.gl.get_error();
            if error == gl::NO_ERROR {
                break;
            }
            self.errors += 1;
            kompoz_gpu::device::log(&format!("OpenGL ES: error {error:#x} ({at})"));
        }
    }
}

/// The context and the window of `surface`, on this target: its drawing buffer with alpha (EGL's configuration
/// RGBA8, an X11 window's its visual's; WebGL's context `alpha`, premultiplied), made opaque as each frame ends
/// unless the window shows what is behind it then ([`GlesDevice::transparent_now`]).
#[cfg(not(target_family = "wasm"))]
fn open(surface: Option<GlesSurface>) -> Result<(Gl, Window), String> {
    let (egl, gl) = crate::egl::Egl::new(surface)?;
    Ok((gl, egl))
}

#[cfg(target_family = "wasm")]
fn open(surface: Option<GlesSurface>) -> Result<(Gl, Window), String> {
    use kompoz_gpu::device::GlesWindow;
    let canvas = match surface.map(|s| s.window) {
        Some(GlesWindow::Canvas(canvas)) => canvas,
        None => 0,
        Some(_) => return Err("the web presents to a canvas".into()),
    };
    // (With alpha always: a context's can't change, and a native layer may come under the canvas later.)
    let gl = Gl::new(canvas, true)?;
    Ok((gl, Canvas { present: canvas != 0, size: (0, 0) }))
}

/// Whether a native layer is under the canvas now (the page's `kompozLayers`: its hole shows it).
#[cfg(target_family = "wasm")]
fn layered(gl: &Gl) -> bool {
    gl.canvas_layered()
}

/// (A window's native layers say so through its surface here: [`GlesSurface::transparent`].)
#[cfg(not(target_family = "wasm"))]
fn layered(_: &Gl) -> bool {
    false
}

#[cfg(target_family = "wasm")]
impl Canvas {
    /// (WebGL's calls each name their context: none is current.)
    fn current(&mut self) {}
    fn has_window(&mut self) -> bool {
        self.present
    }
    fn surface_size(&self) -> (i32, i32) {
        self.size
    }
    fn swap(&mut self) {}
    fn surface_changed(&mut self) {}
    fn lost(&self) -> bool {
        false
    }
}

/// A format's internal format, pixel format and type (uploads': `Bgra8`'s texels are RGBA8's).
fn formats(format: Format) -> (u32, u32, u32) {
    match format {
        Format::Rgba8 | Format::Bgra8 => (gl::RGBA8, gl::RGBA, gl::UNSIGNED_BYTE),
        Format::R16f => (gl::R16F, gl::RED, gl::HALF_FLOAT),
        Format::Rgba32f => (gl::RGBA32F, gl::RGBA, gl::FLOAT),
        Format::Rgba16f => (gl::RGBA16F, gl::RGBA, gl::HALF_FLOAT),
        Format::R8 => (gl::R8, gl::RED, gl::UNSIGNED_BYTE),
        Format::Rg8 => (gl::RG8, gl::RG, gl::UNSIGNED_BYTE),
        Format::R16 => (gl::R16_EXT, gl::RED, gl::UNSIGNED_SHORT),
        Format::Rg16 => (gl::RG16_EXT, gl::RG, gl::UNSIGNED_SHORT),
        Format::Rgb10a2 => (gl::RGB10_A2, gl::RGBA, gl::UNSIGNED_INT_2_10_10_10_REV),
    }
}

fn blend_factor(factor: BlendFactor) -> u32 {
    match factor {
        BlendFactor::Zero => gl::ZERO,
        BlendFactor::One => gl::ONE,
        BlendFactor::SrcAlpha => gl::SRC_ALPHA,
        BlendFactor::OneMinusSrcAlpha => gl::ONE_MINUS_SRC_ALPHA,
        BlendFactor::DstAlpha => gl::DST_ALPHA,
        BlendFactor::OneMinusDstAlpha => gl::ONE_MINUS_DST_ALPHA,
        BlendFactor::SrcColor => gl::SRC_COLOR,
        BlendFactor::OneMinusSrcColor => gl::ONE_MINUS_SRC_COLOR,
        BlendFactor::DstColor => gl::DST_COLOR,
        BlendFactor::OneMinusDstColor => gl::ONE_MINUS_DST_COLOR,
    }
}

fn blend_op(op: BlendOp) -> u32 {
    match op {
        BlendOp::Add => gl::FUNC_ADD,
        BlendOp::Subtract => gl::FUNC_SUBTRACT,
        BlendOp::ReverseSubtract => gl::FUNC_REVERSE_SUBTRACT,
        BlendOp::Min => gl::MIN,
        BlendOp::Max => gl::MAX,
    }
}

/// `rect` within `area` (empty if they don't meet).
fn intersect(rect: IRect, area: IRect) -> IRect {
    let x0 = rect.x.max(area.x);
    let y0 = rect.y.max(area.y);
    let x1 = (rect.x + rect.width).min(area.x + area.width);
    let y1 = (rect.y + rect.height).min(area.y + area.height);
    IRect::new(x0, y0, (x1 - x0).max(0), (y1 - y0).max(0))
}

/// A 32-bit float as a half float's bits (rounded to nearest even; past the range: infinity).
fn half(value: f32) -> u16 {
    let bits = value.to_bits();
    let sign = ((bits >> 16) & 0x8000) as u16;
    let exponent = ((bits >> 23) & 0xff) as i32;
    let mantissa = bits & 0x007f_ffff;
    if exponent == 0xff {
        return sign | 0x7c00 | if mantissa != 0 { 0x200 } else { 0 };
    }
    let e = exponent - 127 + 15;
    if e >= 0x1f {
        return sign | 0x7c00;
    }
    if e <= 0 {
        if e < -10 {
            return sign;
        }
        let m = (mantissa | 0x0080_0000) >> (1 - e);
        let rounded = (m + 0x0fff + ((m >> 13) & 1)) >> 13;
        return sign | rounded as u16;
    }
    let rounded = mantissa + 0x0fff + ((mantissa >> 13) & 1);
    let (e, m) = if rounded & 0x0080_0000 != 0 { (e + 1, 0) } else { (e, rounded >> 13) };
    if e >= 0x1f {
        return sign | 0x7c00;
    }
    sign | ((e as u16) << 10) | m as u16
}

impl Device for GlesDevice {
    fn backend(&self) -> Backend {
        Backend::Gles
    }

    fn device_name(&self) -> String {
        self.name.clone()
    }

    fn validation_errors(&self) -> u32 {
        self.errors
    }

    fn clip_y_down(&self) -> bool {
        true
    }

    fn device_lost(&self) -> bool {
        self.window.lost() || self.gl.context_lost()
    }

    fn create_texture(&mut self, width: i32, height: i32, format: Format, usage: TextureUsage) -> Option<Texture> {
        self.window.current();
        if width <= 0 || height <= 0 || width > self.max_texture || height > self.max_texture {
            return None;
        }
        if !self.supports_format(format) {
            return None;
        }
        if usage.contains(TextureUsage::RENDER_TARGET)
            && matches!(format, Format::R16f | Format::Rgba16f | Format::Rgba32f)
            && !self.float_targets
        {
            return None;
        }
        let levels = if usage.contains(TextureUsage::MIPMAPPED) {
            32 - (width.max(height) as u32).leading_zeros() as i32
        } else {
            1
        };
        let texture = self.make_texture(width, height, format, levels)?;
        let id = self.add_texture(texture, width, height);
        Some(Texture::new(id, self.retired.clone()))
    }

    fn max_texture_dimension(&self) -> i32 {
        self.max_texture
    }

    fn create_pipeline(&mut self, desc: &PipelineDesc<'_>) -> Option<Pipeline> {
        self.window.current();
        let (program, levels) = self.program(desc)?;
        let vertex_array = self.gl.create_vertex_array();
        self.gl.bind_vertex_array(vertex_array);
        for attribute in &desc.instance_attributes {
            self.gl.enable_vertex_attrib_array(attribute.location);
            self.gl.vertex_attrib_divisor(attribute.location, 1);
        }
        self.gl.bind_vertex_array(0);
        let blend = desc.blend.enabled.then(|| {
            let b = desc.blend;
            (
                [
                    blend_factor(b.src_color),
                    blend_factor(b.dst_color),
                    blend_factor(b.src_alpha),
                    blend_factor(b.dst_alpha),
                ],
                blend_op(b.color_op),
                blend_op(b.alpha_op),
            )
        });
        let id = self.next_pipeline;
        self.next_pipeline += 1;
        self.pipelines.insert(
            id,
            Pipe {
                program,
                levels,
                vertex_array,
                attributes: desc.instance_attributes.iter().map(|a| (a.location, a.format, a.offset)).collect(),
                stride: desc.instance_stride,
                textures: desc.textures,
                texel_textures: desc.texel_textures,
                blend,
            },
        );
        self.check_errors("a pipeline made");
        Some(Pipeline::new(PipelineId::new(id), self.retired.clone()))
    }

    fn swapchain_format(&self) -> Format {
        Format::Rgba8
    }

    fn begin_frame(&mut self) {
        self.window.current();
        let index = self.frame % FRAMES_IN_FLIGHT;
        let fence = std::mem::take(&mut self.frames[index].fence);
        if fence != 0 {
            // (Natively waited for, a second at a time; WebGL can't wait — its frames are the browser's to pace.)
            if cfg!(not(target_family = "wasm")) {
                while !self.gl.wait_fence(fence, 1_000_000_000) && !self.device_lost() {}
            }
            self.gl.delete_fence(fence);
        }
        self.frames[index].kept.clear();
        for retired in self.retired.take() {
            match retired {
                Retired::Texture(id) => self.delete_texture(id),
                Retired::Pipeline(id) => {
                    if let Some(pipe) = self.pipelines.remove(&id.raw()) {
                        self.gl.delete_vertex_array(pipe.vertex_array);
                    }
                }
            }
        }
        self.data.clear();
        self.data_uploaded = 0;
        self.uniforms.clear();
        self.uniforms_uploaded = 0;
        self.presenting = false;
    }

    fn swapchain_texture(&mut self) -> Option<TextureId> {
        self.window.current();
        if !self.window.has_window() {
            return None;
        }
        let size = match &self.drawable_size {
            Some(size) => size(),
            None => self.window.surface_size(),
        };
        if size.0 <= 0 || size.1 <= 0 {
            return None;
        }
        #[cfg(not(target_family = "wasm"))]
        self.window.resize(size);
        #[cfg(target_family = "wasm")]
        if self.window.size != size {
            self.window.size = size;
            self.gl.canvas_size(size.0, size.1);
        }
        if let Some(id) = self.swapchain.filter(|id| (id.width(), id.height()) != size) {
            self.delete_texture(id);
            self.swapchain = None;
        }
        if self.swapchain.is_none() {
            let texture = self.make_texture(size.0, size.1, Format::Rgba8, 1)?;
            self.swapchain = Some(self.add_texture(texture, size.0, size.1));
        }
        self.presenting = true;
        self.swapchain
    }

    fn surface_changed(&mut self) {
        self.window.current();
        self.window.surface_changed();
    }

    fn write_frame_data(&mut self, data: &[u8], alignment: usize) -> Option<BufferRef> {
        let alignment = alignment.max(16);
        let offset = self.data.len().next_multiple_of(alignment);
        self.data.resize(offset, 0);
        self.data.extend_from_slice(data);
        Some(BufferRef::new(0, offset as u64))
    }

    fn upload(&mut self, texture: TextureId, region: IRect, pixels: &[u8], row_bytes: usize) {
        self.window.current();
        let Some(tex) = self.texture(texture) else { return };
        if region.is_empty() {
            return;
        }
        let (name, format) = (tex.name, tex.format);
        let (_, pixel_format, ty) = formats(format);
        let texel = format.bytes_per_texel();
        let width = region.width as usize;
        let rows = region.height as usize;
        let needed = row_bytes * (rows - 1) + width * texel;
        if pixels.len() < needed {
            kompoz_gpu::device::log("OpenGL ES: an upload of fewer texels than its region");
            return;
        }
        self.gl.active_texture(0);
        self.gl.bind_texture(gl::TEXTURE_2D, name);
        if row_bytes.is_multiple_of(texel) {
            self.gl.pixel_store(gl::UNPACK_ROW_LENGTH, (row_bytes / texel) as i32);
            self.gl.tex_sub_image_2d(
                gl::TEXTURE_2D,
                0,
                region.x,
                region.y,
                region.width,
                region.height,
                pixel_format,
                ty,
                &pixels[..needed],
            );
            self.gl.pixel_store(gl::UNPACK_ROW_LENGTH, 0);
        } else {
            let packed: Vec<u8> =
                (0..rows).flat_map(|r| &pixels[r * row_bytes..r * row_bytes + width * texel]).copied().collect();
            self.gl.tex_sub_image_2d(
                gl::TEXTURE_2D,
                0,
                region.x,
                region.y,
                region.width,
                region.height,
                pixel_format,
                ty,
                &packed,
            );
        }
        self.check_errors("an upload");
    }

    fn begin_pass(&mut self, target: TextureId, clear: Option<ClearColor>, _reads: &[TextureId], area: Option<IRect>) {
        self.window.current();
        self.end_pass_now();
        if !self.bind_framebuffer(target, gl::FRAMEBUFFER) {
            return;
        }
        let (width, height) = (target.width(), target.height());
        let full = IRect::new(0, 0, width, height);
        let area = area.map_or(full, |a| intersect(a, full));
        // (Units of textures a pass before bound let go of: none is this pass's target.)
        for unit in 0..MAX_TEXTURES as u32 {
            self.gl.active_texture(unit);
            self.gl.bind_texture(gl::TEXTURE_2D, 0);
        }
        self.gl.viewport(0, 0, width, height);
        self.gl.enable(gl::SCISSOR_TEST);
        self.gl.scissor(area.x, area.y, area.width, area.height);
        if let Some(c) = clear {
            self.gl.disable(gl::BLEND);
            self.gl.color_mask(true);
            self.gl.clear_color(c.r, c.g, c.b, c.a);
            self.gl.clear(gl::COLOR_BUFFER_BIT);
        }
        self.pass = Some(Pass { width, height, area, pipeline: None, uniforms: None, textures: [None; MAX_TEXTURES] });
    }

    fn set_pipeline(&mut self, pipeline: PipelineId) {
        let Some(pass) = self.pass.as_mut() else { return };
        let Some(pipe) = self.pipelines.get(&pipeline.raw()) else { return };
        pass.pipeline = Some(pipeline);
        self.gl.use_program(pipe.program);
        match pipe.blend {
            Some((factors, color, alpha)) => {
                self.gl.enable(gl::BLEND);
                self.gl.blend(factors, color, alpha);
            }
            None => self.gl.disable(gl::BLEND),
        }
    }

    fn set_scissor(&mut self, rect: IRect) {
        let Some(pass) = &self.pass else { return };
        let r = intersect(rect, pass.area);
        let _ = (pass.width, pass.height);
        self.gl.scissor(r.x, r.y, r.width, r.height);
    }

    fn set_uniforms(&mut self, data: &[u8]) {
        if self.pass.is_none() {
            return;
        }
        let offset = self.uniforms.len().next_multiple_of(self.uniform_alignment);
        self.uniforms.resize(offset, 0);
        self.uniforms.extend_from_slice(&data[..data.len().min(UNIFORM_RANGE)]);
        self.uniforms.resize(offset + UNIFORM_RANGE, 0);
        if let Some(pass) = self.pass.as_mut() {
            pass.uniforms = Some(offset);
        }
    }

    fn set_texture(&mut self, slot: usize, texture: TextureId, sampler: Sampler) {
        if let Some(pass) = self.pass.as_mut()
            && slot < MAX_TEXTURES
        {
            pass.textures[slot] = Some((texture, sampler));
        }
    }

    fn draw(&mut self, instances: Option<BufferRef>, vertex_count: u32, instance_count: u32) {
        let Some(pipeline) = self.pass.as_ref().and_then(|p| p.pipeline) else { return };
        self.upload_frame_data();
        let frame = self.frame % FRAMES_IN_FLIGHT;
        let (data, uniforms) = (self.frames[frame].data, self.frames[frame].uniforms);
        let Some(pass) = self.pass.as_ref() else { return };
        let (bound, uniform_offset) = (pass.textures, pass.uniforms);
        let Some(pipe) = self.pipelines.get(&pipeline.raw()) else { return };
        let (program, levels, vertex_array, stride, textures, texel_textures) =
            (pipe.program, pipe.levels, pipe.vertex_array, pipe.stride, pipe.textures, pipe.texel_textures);
        let attributes = pipe.attributes.clone();
        if let Some(offset) = uniform_offset {
            self.gl.bind_buffer_range(gl::UNIFORM_BUFFER, 0, uniforms, offset, UNIFORM_RANGE);
        }
        // (A pipeline made since set_pipeline used its program.)
        self.gl.use_program(program);
        self.gl.bind_vertex_array(vertex_array);
        if let Some(instances) = instances {
            self.gl.bind_buffer(gl::ARRAY_BUFFER, data);
            let base = instances.offset() as usize;
            for (location, format, offset) in attributes {
                let at = base + offset as usize;
                match format {
                    VertexFormat::Float => self.gl.vertex_attrib_pointer(location, 1, gl::FLOAT, stride as i32, at),
                    VertexFormat::Float2 => self.gl.vertex_attrib_pointer(location, 2, gl::FLOAT, stride as i32, at),
                    VertexFormat::Float3 => self.gl.vertex_attrib_pointer(location, 3, gl::FLOAT, stride as i32, at),
                    VertexFormat::Float4 => self.gl.vertex_attrib_pointer(location, 4, gl::FLOAT, stride as i32, at),
                    VertexFormat::UInt4 => {
                        self.gl.vertex_attrib_i_pointer(location, 4, gl::UNSIGNED_INT, stride as i32, at)
                    }
                }
            }
        }
        for (slot, entry) in bound.iter().enumerate().take(textures) {
            let Some((id, mut sampler)) = *entry else { continue };
            let Some((name, tex_levels)) = self.texture(id).map(|t| (t.name, t.levels)) else { continue };
            if texel_textures & (1 << slot) != 0 {
                sampler.filter = Filter::Nearest;
            }
            let sampler = self.sampler(sampler);
            self.gl.active_texture(slot as u32);
            self.gl.bind_texture(gl::TEXTURE_2D, name);
            self.gl.bind_sampler(slot as u32, sampler);
            if slot == 0 && levels != -1 {
                self.gl.uniform_1i(levels, tex_levels);
            }
        }
        self.gl.draw_arrays_instanced(gl::TRIANGLES, 0, vertex_count as i32, instance_count as i32);
    }

    fn end_pass(&mut self) {
        self.end_pass_now();
        self.check_errors("a pass");
    }

    fn generate_mipmaps(&mut self, texture: TextureId) {
        self.window.current();
        let Some(tex) = self.texture(texture) else { return };
        if tex.levels <= 1 {
            return;
        }
        let name = tex.name;
        self.gl.active_texture(0);
        self.gl.bind_texture(gl::TEXTURE_2D, name);
        self.gl.generate_mipmap(gl::TEXTURE_2D);
    }

    fn discard(&mut self, texture: TextureId) {
        self.window.current();
        if self.bind_framebuffer(texture, gl::FRAMEBUFFER) {
            self.gl.invalidate_framebuffer(gl::FRAMEBUFFER, gl::COLOR_ATTACHMENT0);
        }
    }

    #[cfg(target_family = "wasm")]
    fn copy_external_image(&mut self, source: u32, texture: TextureId) -> bool {
        self.window.current();
        let Some(name) = self.texture(texture).map(|t| t.name) else { return false };
        self.gl.active_texture(0);
        self.gl.bind_texture(gl::TEXTURE_2D, name);
        self.gl.tex_sub_image_source(source, 0, 0)
    }

    fn supports_format(&self, format: Format) -> bool {
        match format {
            Format::R16 | Format::Rg16 => self.norm16,
            _ => true,
        }
    }

    fn keep_until_done(&mut self, object: Box<dyn std::any::Any>) {
        self.frames[self.frame % FRAMES_IN_FLIGHT].kept.push(object);
    }

    fn copy_texture(&mut self, source: TextureId, region: IRect, destination: TextureId, x: i32, y: i32) {
        self.window.current();
        if region.is_empty() || !self.bind_framebuffer(source, gl::READ_FRAMEBUFFER) {
            return;
        }
        if !self.bind_framebuffer(destination, gl::DRAW_FRAMEBUFFER) {
            return;
        }
        self.gl.disable(gl::SCISSOR_TEST);
        self.gl.blit_framebuffer(
            [region.x, region.y, region.x + region.width, region.y + region.height],
            [x, y, x + region.width, y + region.height],
            gl::COLOR_BUFFER_BIT,
            gl::NEAREST,
        );
        self.check_errors("a copy");
    }

    fn read_pixels(&mut self, texture: TextureId, region: IRect) -> Vec<u8> {
        self.window.current();
        if region.is_empty() || !self.bind_framebuffer(texture, gl::READ_FRAMEBUFFER) {
            return Vec::new();
        }
        let format = texture.format();
        let count = (region.width * region.height) as usize;
        let read = |gl: &Gl, pixel_format: u32, ty: u32, bytes: usize| {
            let mut out = vec![0u8; count * bytes];
            gl.read_pixels(region.x, region.y, region.width, region.height, pixel_format, ty, &mut out);
            out
        };
        let pixels = match format {
            Format::Rgba8 | Format::Bgra8 => read(&self.gl, gl::RGBA, gl::UNSIGNED_BYTE, 4),
            Format::Rgb10a2 => read(&self.gl, gl::RGBA, gl::UNSIGNED_INT_2_10_10_10_REV, 4),
            Format::R8 | Format::Rg8 => {
                let n = format.bytes_per_texel();
                read(&self.gl, gl::RGBA, gl::UNSIGNED_BYTE, 4)
                    .as_chunks::<4>()
                    .0
                    .iter()
                    .flat_map(|p| p[..n].to_vec())
                    .collect()
            }
            Format::R16 | Format::Rg16 => {
                let n = format.bytes_per_texel();
                read(&self.gl, gl::RGBA, gl::UNSIGNED_SHORT, 8)
                    .as_chunks::<8>()
                    .0
                    .iter()
                    .flat_map(|p| p[..n].to_vec())
                    .collect()
            }
            Format::Rgba32f => read(&self.gl, gl::RGBA, gl::FLOAT, 16),
            Format::R16f | Format::Rgba16f => {
                let channels = if format == Format::R16f { 1 } else { 4 };
                read(&self.gl, gl::RGBA, gl::FLOAT, 16)
                    .as_chunks::<16>()
                    .0
                    .iter()
                    .flat_map(|p| {
                        (0..channels).flat_map(move |c| {
                            half(f32::from_le_bytes([p[c * 4], p[c * 4 + 1], p[c * 4 + 2], p[c * 4 + 3]])).to_le_bytes()
                        })
                    })
                    .collect()
            }
        };
        self.check_errors("a read");
        pixels
    }

    fn end_frame(&mut self, present: bool) {
        self.window.current();
        self.end_pass_now();
        if present
            && self.presenting
            && let Some(swapchain) = self.swapchain
            && self.bind_framebuffer(swapchain, gl::READ_FRAMEBUFFER)
        {
            let (w, h) = (swapchain.width(), swapchain.height());
            // (A Wayland window's buffer of another size than its frame's: logged as an error with validation on.)
            #[cfg(not(target_family = "wasm"))]
            if self.validation
                && let Some((sw, sh)) = self.window.wrong_size()
            {
                self.errors += 1;
                kompoz_gpu::device::log(&format!(
                    "OpenGL ES: error: the window's surface is {sw}x{sh}, its frame {w}x{h}"
                ));
            }
            self.gl.bind_framebuffer(gl::DRAW_FRAMEBUFFER, 0);
            self.gl.disable(gl::SCISSOR_TEST);
            // (Upside down: the texture's row 0 is the top, the window's the bottom.)
            self.gl.blit_framebuffer([0, 0, w, h], [0, h, w, 0], gl::COLOR_BUFFER_BIT, gl::NEAREST);
            if !self.transparent_now() {
                self.gl.bind_framebuffer(gl::FRAMEBUFFER, 0);
                self.gl.alpha_mask(true);
                self.gl.clear_color(0.0, 0.0, 0.0, 1.0);
                self.gl.clear(gl::COLOR_BUFFER_BIT);
                self.gl.alpha_mask(false);
            }
            self.window.swap();
        }
        let index = self.frame % FRAMES_IN_FLIGHT;
        self.frames[index].fence = self.gl.fence();
        self.gl.flush();
        self.check_errors("a frame");
        self.frame += 1;
    }

    fn wait_idle(&mut self) {
        self.window.current();
        self.gl.finish();
    }
}

impl Drop for GlesDevice {
    fn drop(&mut self) {
        self.window.current();
        self.gl.finish();
        for frame in &mut self.frames {
            frame.kept.clear();
            if frame.fence != 0 {
                self.gl.delete_fence(frame.fence);
            }
            for buffer in [frame.data, frame.uniforms] {
                if buffer != 0 {
                    self.gl.delete_buffer(buffer);
                }
            }
        }
        for pipe in self.pipelines.values() {
            self.gl.delete_vertex_array(pipe.vertex_array);
        }
        for program in self.programs.values() {
            self.gl.release_location(program.levels);
            self.gl.delete_program(program.name);
        }
        for &sampler in self.samplers.values() {
            self.gl.delete_sampler(sampler);
        }
        for slot in &mut self.slots {
            if let Some(texture) = slot.texture.take() {
                if texture.framebuffer != 0 {
                    self.gl.delete_framebuffer(texture.framebuffer);
                }
                self.gl.delete_texture(texture.name);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn half_floats_round_as_gpus_do() {
        for (value, bits) in [
            (0.0f32, 0x0000u16),
            (1.0, 0x3c00),
            (-2.0, 0xc000),
            (0.5, 0x3800),
            (65504.0, 0x7bff),
            (1.0e6, 0x7c00),
            (5.960_464_5e-8, 0x0001),
            (0.333_333_34, 0x3555),
        ] {
            assert_eq!(half(value), bits, "{value}");
        }
        assert_eq!(half(f32::NAN) & 0x7e00, 0x7e00);
    }

    #[test]
    fn renderers_on_the_cpu_are_known_by_name() {
        for cpu in [
            "llvmpipe (LLVM 22.1.2, 256 bits)",
            "softpipe",
            "Mesa X11 swrast",
            "Google SwiftShader",
            "ANGLE (Google, Vulkan 1.3.0 (SwiftShader Device (Subzero) (0x0000C0DE)), SwiftShader driver)",
            "zink Vulkan 1.4(llvmpipe (LLVM 22.1.2, 256 bits) (MESA_LLVMPIPE))",
            "Apple Software Renderer",
        ] {
            assert!(on_the_cpu(cpu), "{cpu}");
        }
        for gpu in [
            "NVIDIA GeForce RTX 4060/PCIe/SSE2",
            "Mesa Intel(R) Graphics (RPL-P)",
            "AMD Radeon RX 6600 (radeonsi, navi23, LLVM 22.1.2, DRM 3.64)",
            "Adreno (TM) 740",
            "Mali-G78",
            "virgl (NVIDIA GeForce RTX 4060)",
        ] {
            assert!(!on_the_cpu(gpu), "{gpu}");
        }
    }

    #[test]
    fn scissors_stay_in_the_pass() {
        let area = IRect::new(10, 10, 100, 50);
        assert_eq!(intersect(IRect::new(0, 0, 20, 20), area), IRect::new(10, 10, 10, 10));
        assert!(intersect(IRect::new(200, 0, 5, 5), area).is_empty());
    }
}
