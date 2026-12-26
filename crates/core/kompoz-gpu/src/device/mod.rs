//! The GPU renderer's hardware layer: the little of a graphics API
//! the renderer needs, implemented once for each native API (Vulkan on Linux, Windows and Android; Metal on Apple's
//! systems and WebGPU on the web, each the only one there: [`NATIVE_BACKEND`]; (stage 19) Direct3D 11 on Windows
//! too, beside Vulkan: [`GpuBackend`] and [`gpu_plan`] say which is tried first). It is explicit like those APIs and
//! small: textures, pipelines made up front, render passes that say which textures they read, and per-frame memory
//! for what the CPU hands the GPU once. The renderer does the rest.
//!
//! Which backends a build has is the target's: [`vulkan`] (and `ash`) where Vulkan is the API, nowhere else (not on
//! Apple's systems, where Metal is, nor on the web, which has no Vulkan loader); `metal` on Apple's systems; `webgpu`
//! on the web; `d3d11` on Windows. (stage 20) OpenGL ES 3 / WebGL 2 on Linux, Android and the web is a backend of
//! another crate's, kompoz-gpu-gles (the `gles` library), there only when an app adds it: it registers itself
//! ([`register_backend`]) and draws with the handles below ([`TextureId::new`], [`RetiredQueue`] …).
//! [`create`] asked for a backend the build hasn't says it has no such backend. What presenting needs
//! from each window system is in [`Surface`]; reading pixels back is synchronous where the API can wait
//! ([`Device::read_pixels`]) and through a callback everywhere ([`Device::read_pixels_async`]: WebGPU can only map a
//! buffer asynchronously).
//!
//! ```text
//! device.begin_frame();
//! device.upload(atlas.id(), region, &pixels, row_bytes);          // outside passes
//! let target = device.swapchain_texture()?;
//! device.begin_pass(target, Some(clear), &[atlas.id()], None);
//! device.set_pipeline(pipeline.id());
//! device.set_texture(0, atlas.id(), sampler);
//! let instances = device.write_frame_data(&prims, 16);
//! device.draw(instances, 6, count);                               // instanced quads, made in the vertex shader
//! device.end_pass();
//! device.end_frame(true);
//! ```
//!
//! Textures and pipelines are opaque handles ([`TextureId`], [`PipelineId`]) the calls take, owned by RAII values
//! ([`Texture`], [`Pipeline`]) whose drop hands them back to the device, which destroys them once the GPU is done
//! with the frames that may use them.
//!
//! The environment:
//! - `KOMPOZ_GPU_VALIDATION=1`: the API's validation on where it has one (Vulkan's `VK_LAYER_KHRONOS_validation`;
//!   Metal's API validation is the environment's `MTL_DEBUG_LAYER=1`, which Metal reads itself: see `metal`),
//!   its messages logged and its errors counted ([`Device::validation_errors`]: tests want none).
//! - `KOMPOZ_GPU_DEVICE=<part of a name>`: the GPU whose name has it ("Intel", "RTX", "llvmpipe"), else an
//!   integrated one (it saves power), else a discrete one, else any.
//! - `KOMPOZ_GPU_REQUIRED=1` ([`gpu_required`]): no device is a failure (CI), not a reason to skip, for the tests.

#[cfg(windows)]
pub mod d3d11;
#[cfg(target_vendor = "apple")]
pub mod metal;
mod pipeline_cache;
#[cfg(any(windows, test))]
mod shader_cache;
#[cfg(not(any(target_family = "wasm", target_vendor = "apple")))]
pub mod vulkan;
#[cfg(target_family = "wasm")]
pub mod webgpu;

use kompoz_graphics::colorimetry::HdrMetadata;
use kompoz_graphics::external::ExternalImage;
pub use pipeline_cache::{
    FNV1A_BASIS, fnv1a, fnv1a_from, pipeline_cache_contents, pipeline_cache_file, read_pipeline_cache,
    write_pipeline_cache,
};

use std::fmt;
use std::ops::BitOr;
use std::path::PathBuf;
use std::sync::{Arc, Mutex, RwLock};

/// The graphics APIs a device is made on. (More may come — Direct3D 12 beside Direct3D 11, say —: matches on it
/// have a catch-all arm.)
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
#[non_exhaustive]
pub enum Backend {
    Vulkan,
    Metal,
    WebGpu,
    /// (stage 19) Windows' Direct3D 11 (feature level 11_0 or later, else WARP: Windows' own on the CPU).
    D3D11,
    /// (stage 20) OpenGL ES 3.0 through EGL (Linux, Android), WebGL 2 on the web: kompoz-gpu-gles', where an app
    /// added it (the `gles` library).
    Gles,
}

/// The graphics API this target draws with: Metal on Apple's systems, WebGPU on the web, Vulkan elsewhere.
pub const NATIVE_BACKEND: Backend = if cfg!(target_vendor = "apple") {
    Backend::Metal
} else if cfg!(target_family = "wasm") {
    Backend::WebGpu
} else {
    Backend::Vulkan
};

/// Whether this build of KompozR has a device for `backend` (Vulkan's where it is the target's API, Metal's on Apple's
/// systems, WebGPU's on the web, Direct3D 11's on Windows; (stage 20) OpenGL ES's where kompoz-gpu-gles registered
/// it: [`register_backend`]).
pub fn has_backend(backend: Backend) -> bool {
    match backend {
        Backend::Vulkan => cfg!(not(any(target_family = "wasm", target_vendor = "apple"))),
        Backend::Metal => cfg!(target_vendor = "apple"),
        Backend::WebGpu => cfg!(target_family = "wasm"),
        Backend::D3D11 => cfg!(windows),
        Backend::Gles => registered(backend).is_some(),
    }
}

/// (stage 20) A backend of another crate's (kompoz-gpu-gles' OpenGL ES): which it is, and how its devices are made.
#[derive(Clone, Copy, Debug)]
pub struct BackendFactory {
    pub backend: Backend,
    /// A device presenting to the surface, as [`create`] gives one.
    pub create: fn(Surface) -> Result<Box<dyn Device>, String>,
}

static FACTORIES: RwLock<Vec<BackendFactory>> = RwLock::new(Vec::new());

/// (stage 20) A backend registered by the crate that has it (kompoz-gpu-gles, as its library registers, or a test's
/// `kompoz_gpu_gles::install()`): [`create`] makes its devices, [`has_backend`] says it is there, the platform's
/// automatic order takes it in. Registering one again replaces it.
pub fn register_backend(factory: BackendFactory) {
    let mut factories = FACTORIES.write().unwrap_or_else(|e| e.into_inner());
    factories.retain(|f| f.backend != factory.backend);
    factories.push(factory);
}

/// The factory registered for `backend`, if one is.
pub fn registered(backend: Backend) -> Option<BackendFactory> {
    FACTORIES.read().unwrap_or_else(|e| e.into_inner()).iter().find(|f| f.backend == backend).copied()
}

impl Backend {
    /// Its name, as messages and `KOMPOZ_GPU` have it.
    pub fn name(self) -> &'static str {
        match self {
            Backend::Vulkan => "vulkan",
            Backend::Metal => "metal",
            Backend::WebGpu => "webgpu",
            Backend::D3D11 => "d3d11",
            Backend::Gles => "gles",
        }
    }

    /// The backend of a name ([`name`](Backend::name)'s; "direct3d11", "opengles", "webgl2" too).
    pub fn from_name(name: &str) -> Option<Backend> {
        Some(match name.trim().to_ascii_lowercase().as_str() {
            "vulkan" => Backend::Vulkan,
            "metal" => Backend::Metal,
            "webgpu" => Backend::WebGpu,
            "d3d11" | "direct3d11" => Backend::D3D11,
            "gles" | "gles3" | "opengles" | "webgl" | "webgl2" => Backend::Gles,
            _ => return None,
        })
    }

    /// Its name for people ("Vulkan", "Direct3D 11", "OpenGL ES 3", on the web "WebGL 2").
    pub fn display_name(self) -> &'static str {
        match self {
            Backend::Vulkan => "Vulkan",
            Backend::Metal => "Metal",
            Backend::WebGpu => "WebGPU",
            Backend::D3D11 => "Direct3D 11",
            Backend::Gles if cfg!(target_family = "wasm") => "WebGL 2",
            Backend::Gles => "OpenGL ES 3",
        }
    }
}

/// 8 bits a channel, not sRGB-encoded: colors are blended as they are stored, as Android and Skia do. `R16f`: one
/// 16-bit float channel, drawn into with additive blending (the path renderer's coverage). `Rgba32f`: four 32-bit
/// floats, uploaded and read with nearest filtering (gradients' stops). `Rgba16f`: four 16-bit floats, drawn into and
/// blended as `Rgba8` is (a progressive blur's mask, finer than 8 bits; a frame for an HDR display, its values past 1).
/// (stage 17 V7) `R8`, `Rg8`, `R16`, `Rg16`: one or two unsigned normalized channels, sampled (a video frame's planes:
/// luma, chroma). `Rgb10a2`: 10 bits a color and 2 of alpha (an HDR10 swapchain's).
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Format {
    Rgba8,
    Bgra8,
    R16f,
    Rgba32f,
    Rgba16f,
    R8,
    Rg8,
    R16,
    Rg16,
    Rgb10a2,
}

impl Format {
    /// A texel's size in bytes.
    pub const fn bytes_per_texel(self) -> usize {
        match self {
            Format::Rgba32f => 16,
            Format::Rgba16f => 8,
            Format::R16f | Format::Rg8 | Format::R16 => 2,
            Format::R8 => 1,
            Format::Rgba8 | Format::Bgra8 | Format::Rg16 | Format::Rgb10a2 => 4,
        }
    }
}

/// What a texture is made for. `MIPMAPPED`: copies halved and halved again down to a texel, made by
/// [`Device::generate_mipmaps`].
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Default)]
pub struct TextureUsage(u8);

impl TextureUsage {
    pub const SAMPLED: TextureUsage = TextureUsage(1);
    pub const RENDER_TARGET: TextureUsage = TextureUsage(2);
    pub const MIPMAPPED: TextureUsage = TextureUsage(4);

    /// Whether it has all of `other`'s.
    pub const fn contains(self, other: TextureUsage) -> bool {
        self.0 & other.0 == other.0
    }

    /// Both's (`|`, in constants).
    pub const fn union(self, other: TextureUsage) -> TextureUsage {
        TextureUsage(self.0 | other.0)
    }
}

impl BitOr for TextureUsage {
    type Output = TextureUsage;
    fn bitor(self, other: TextureUsage) -> TextureUsage {
        TextureUsage(self.0 | other.0)
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Default)]
pub enum Filter {
    Nearest,
    #[default]
    Linear,
}

/// Beyond the edges: the edge texel, the texture again, or mirrored. (Transparent past them, which not every API's
/// samplers can do, is the shaders'.)
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Default)]
pub enum Wrap {
    #[default]
    Clamp,
    Repeat,
    Mirror,
}

/// How a texture is sampled. `mipmaps`: from a mipmapped texture's copy nearest the size it is drawn at (else its
/// full size).
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Default)]
pub struct Sampler {
    pub filter: Filter,
    pub wrap_u: Wrap,
    pub wrap_v: Wrap,
    pub mipmaps: bool,
}

/// An entry point's code for each backend the target has (generated from the Slang shaders), and only for those: a
/// binary holds no shader form it can't use. SPIR-V where Vulkan is (Linux, Android, Windows and the other Unixes),
/// MSL source on Apple's systems (Metal), WGSL source on the web (WebGPU), HLSL source on Windows (Direct3D 11's: its
/// specialization constants the macros `KOMPOZ_CONSTANT_<id>`, its vertex inputs at semantics `KZ<location>`, its
/// uniforms at constant buffer 0, texture and sampler i at registers i); (stage 20) GLSL ES 3.00 source on Linux,
/// Android and the web (OpenGL ES 3 / WebGL 2's, kompoz-gpu-gles': its specialization constants the macros
/// `SPIRV_CROSS_CONSTANT_ID_<id>`, its uniforms the one uniform block, texture i the sampler `kz_texture<i>`, the
/// varyings `kz_v<location>`), empty unless kompoz-gpu's `gles` feature is on (kompoz-gpu-gles turns it on).
#[derive(Clone, Copy, Debug)]
pub struct ShaderCode {
    #[cfg(not(any(target_family = "wasm", target_vendor = "apple")))]
    pub spirv: &'static [u8],
    #[cfg(target_vendor = "apple")]
    pub msl: &'static str,
    #[cfg(target_family = "wasm")]
    pub wgsl: &'static str,
    #[cfg(windows)]
    pub hlsl: &'static str,
    #[cfg(any(target_os = "linux", target_os = "android", target_family = "wasm"))]
    pub glsl: &'static str,
    pub entry: &'static str,
}

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum VertexFormat {
    Float,
    Float2,
    Float3,
    Float4,
    UInt4,
}

/// An attribute of each instance: where the vertex shader finds it (`location`) and where it is in the instance.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct VertexAttribute {
    pub location: u32,
    pub format: VertexFormat,
    pub offset: u32,
}

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum BlendFactor {
    Zero,
    One,
    SrcAlpha,
    OneMinusSrcAlpha,
    DstAlpha,
    OneMinusDstAlpha,
    SrcColor,
    OneMinusSrcColor,
    DstColor,
    OneMinusDstColor,
}

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum BlendOp {
    Add,
    Subtract,
    ReverseSubtract,
    Min,
    Max,
}

/// How what a pipeline draws mixes with what is there. [`BlendState::OFF`]: the color written as it is. The
/// default: premultiplied source over.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct BlendState {
    pub enabled: bool,
    pub src_color: BlendFactor,
    pub dst_color: BlendFactor,
    pub src_alpha: BlendFactor,
    pub dst_alpha: BlendFactor,
    pub color_op: BlendOp,
    pub alpha_op: BlendOp,
}

impl BlendState {
    /// Premultiplied source over.
    pub const SRC_OVER: BlendState = BlendState {
        enabled: true,
        src_color: BlendFactor::One,
        dst_color: BlendFactor::OneMinusSrcAlpha,
        src_alpha: BlendFactor::One,
        dst_alpha: BlendFactor::OneMinusSrcAlpha,
        color_op: BlendOp::Add,
        alpha_op: BlendOp::Add,
    };
    /// The color written as it is.
    pub const OFF: BlendState = BlendState { enabled: false, ..BlendState::SRC_OVER };

    /// The blend unit on, with these factors and adding.
    pub const fn factors(
        src_color: BlendFactor,
        dst_color: BlendFactor,
        src_alpha: BlendFactor,
        dst_alpha: BlendFactor,
    ) -> BlendState {
        BlendState {
            enabled: true,
            src_color,
            dst_color,
            src_alpha,
            dst_alpha,
            color_op: BlendOp::Add,
            alpha_op: BlendOp::Add,
        }
    }
}

impl Default for BlendState {
    fn default() -> BlendState {
        BlendState::SRC_OVER
    }
}

/// The most bytes of uniforms a pipeline has ([`Device::set_uniforms`]).
pub const MAX_UNIFORMS: usize = 128;
/// The most textures a pipeline samples.
pub const MAX_TEXTURES: usize = 6;

/// A pipeline to make. Every pipeline binds the same way: up to [`MAX_UNIFORMS`] bytes of uniforms both stages see
/// ([`Device::set_uniforms`]), `textures` textures each with its own sampler (bindings 1, 2, … in the shaders), and
/// one buffer of per-instance attributes (no per-vertex ones: the vertex shader makes each instance's vertices from
/// the vertex index).
#[derive(Clone, Debug)]
pub struct PipelineDesc<'a> {
    pub vertex: &'a ShaderCode,
    pub fragment: &'a ShaderCode,
    pub instance_attributes: Vec<VertexAttribute>,
    /// An instance's size in bytes (0: no instance buffer).
    pub instance_stride: u32,
    pub textures: usize,
    /// The slots (bits) whose textures are read texel by texel, with nearest samplers: they may be `Rgba32f`, which
    /// not every GPU filters (WebGPU binds them so).
    pub texel_textures: u8,
    pub blend: BlendState,
    /// The format of the targets it draws into.
    pub target: Format,
    /// The fragment shader's specialization constants 0, 1, … (its `[vk::constant_id]` ones, all ints): what this
    /// pipeline's shader is made for. Those not given keep their defaults.
    pub constants: Vec<i32>,
    /// (stage 17 V7) Slot 0 sampled through a sampler YCbCr conversion of the device's
    /// ([`Device::sampler_conversion`] of the texture it is for: Android's decoders' buffers): the pipeline is made
    /// for textures of that conversion. None: plain samplers.
    pub ycbcr_layout: Option<u64>,
}

impl<'a> PipelineDesc<'a> {
    /// A pipeline of these shaders drawing into `Rgba8` with source over, without instances, textures or constants.
    pub fn new(vertex: &'a ShaderCode, fragment: &'a ShaderCode) -> PipelineDesc<'a> {
        PipelineDesc {
            vertex,
            fragment,
            instance_attributes: Vec::new(),
            instance_stride: 0,
            textures: 0,
            texel_textures: 0,
            blend: BlendState::SRC_OVER,
            target: Format::Rgba8,
            constants: Vec::new(),
            ycbcr_layout: None,
        }
    }
}

/// Memory the CPU wrote this frame and the GPU reads once: where it is, for [`Device::draw`].
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct BufferRef {
    buffer: u64,
    offset: u64,
}

impl BufferRef {
    /// The backend's buffer and the offset in it.
    pub fn new(buffer: u64, offset: u64) -> BufferRef {
        BufferRef { buffer, offset }
    }

    /// The backend's buffer.
    pub fn buffer(self) -> u64 {
        self.buffer
    }

    /// Where it starts in its buffer, in bytes.
    pub fn offset(self) -> u64 {
        self.offset
    }
}

/// A rectangle of whole pixels.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Default)]
pub struct IRect {
    pub x: i32,
    pub y: i32,
    pub width: i32,
    pub height: i32,
}

impl IRect {
    pub const fn new(x: i32, y: i32, width: i32, height: i32) -> IRect {
        IRect { x, y, width, height }
    }

    pub const fn is_empty(self) -> bool {
        self.width <= 0 || self.height <= 0
    }
}

/// What a pass clears its target to (premultiplied).
#[derive(Clone, Copy, PartialEq, Debug, Default)]
pub struct ClearColor {
    pub r: f32,
    pub g: f32,
    pub b: f32,
    pub a: f32,
}

impl ClearColor {
    pub const WHITE: ClearColor = ClearColor::new(1.0, 1.0, 1.0, 1.0);
    pub const TRANSPARENT: ClearColor = ClearColor::new(0.0, 0.0, 0.0, 0.0);

    pub const fn new(r: f32, g: f32, b: f32, a: f32) -> ClearColor {
        ClearColor { r, g, b, a }
    }
}

/// A texture: which of the device's it is, and its size and format (so that what holds the id knows them).
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct TextureId {
    slot: u32,
    generation: u32,
    width: i32,
    height: i32,
    format: Format,
}

impl TextureId {
    /// A texture's id as its device numbers it: its slot in the device's table and the slot's generation (what a
    /// backend makes them with: this crate's, kompoz-gpu-gles').
    pub fn new(slot: u32, generation: u32, width: i32, height: i32, format: Format) -> TextureId {
        TextureId { slot, generation, width, height, format }
    }

    /// Its slot in its device's table.
    pub fn slot(self) -> u32 {
        self.slot
    }

    /// Its slot's generation (the id of a texture destroyed since isn't the slot's next one's).
    pub fn generation(self) -> u32 {
        self.generation
    }

    pub fn width(self) -> i32 {
        self.width
    }

    pub fn height(self) -> i32 {
        self.height
    }

    pub fn format(self) -> Format {
        self.format
    }

    /// All of it.
    pub fn bounds(self) -> IRect {
        IRect::new(0, 0, self.width, self.height)
    }
}

/// A pipeline of the device's.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct PipelineId(u64);

impl PipelineId {
    /// A pipeline's id as its device numbers it (what a backend makes them with).
    pub fn new(raw: u64) -> PipelineId {
        PipelineId(raw)
    }

    /// Its device's number.
    pub fn raw(self) -> u64 {
        self.0
    }
}

/// What was let go of, for the device to destroy once the GPU is done with it.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Retired {
    Texture(TextureId),
    Pipeline(PipelineId),
}

/// Where dropped textures and pipelines go (from any thread: pipelines are made on others too): a device's, handed
/// to the [`Texture`]s and [`Pipeline`]s it makes, read as it begins each frame.
#[derive(Default)]
pub struct RetiredQueue(Mutex<Vec<Retired>>);

impl RetiredQueue {
    fn push(&self, retired: Retired) {
        self.0.lock().unwrap_or_else(|e| e.into_inner()).push(retired);
    }

    /// What was let go of since the last call.
    pub fn take(&self) -> Vec<Retired> {
        std::mem::take(&mut *self.0.lock().unwrap_or_else(|e| e.into_inner()))
    }
}

/// A texture the device made: dropped, it is destroyed once the GPU is done with the frames that may use it.
pub struct Texture {
    id: TextureId,
    retired: Arc<RetiredQueue>,
}

impl Texture {
    /// The texture `id` of a device whose dropped textures go to `retired` (what a backend makes them with).
    pub fn new(id: TextureId, retired: Arc<RetiredQueue>) -> Texture {
        Texture { id, retired }
    }

    pub fn id(&self) -> TextureId {
        self.id
    }

    pub fn width(&self) -> i32 {
        self.id.width
    }

    pub fn height(&self) -> i32 {
        self.id.height
    }

    pub fn format(&self) -> Format {
        self.id.format
    }
}

impl Drop for Texture {
    fn drop(&mut self) {
        self.retired.push(Retired::Texture(self.id));
    }
}

impl fmt::Debug for Texture {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_tuple("Texture").field(&self.id).finish()
    }
}

/// A pipeline the device made: dropped, it is destroyed once the GPU is done with the frames that may use it.
pub struct Pipeline {
    id: PipelineId,
    retired: Arc<RetiredQueue>,
}

impl Pipeline {
    /// The pipeline `id` of a device whose dropped pipelines go to `retired` (what a backend makes them with).
    pub fn new(id: PipelineId, retired: Arc<RetiredQueue>) -> Pipeline {
        Pipeline { id, retired }
    }

    pub fn id(&self) -> PipelineId {
        self.id
    }
}

impl Drop for Pipeline {
    fn drop(&mut self) {
        self.retired.push(Retired::Pipeline(self.id));
    }
}

impl fmt::Debug for Pipeline {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_tuple("Pipeline").field(&self.id).finish()
    }
}

/// Makes pipelines on any thread while the device goes on with its frames (the renderer warms its pipelines on
/// another); what a device gives where its API can ([`Device::pipeline_factory`]).
pub trait PipelineFactory: Send + Sync {
    /// The pipeline, or none if the driver couldn't make it (or the device is gone).
    fn create_pipeline(&self, desc: &PipelineDesc<'_>) -> Option<Pipeline>;
}

/// What the window system gives a backend to present to (filled by the platform layer); the default draws only
/// into textures. Each target has its backend's field: `vulkan` where Vulkan is the API, `metal` on Apple's
/// systems, `webgpu` on the web.
#[derive(Default)]
pub struct Surface {
    /// Vulkan: what presenting needs; none to draw only into textures.
    #[cfg(not(any(target_family = "wasm", target_vendor = "apple")))]
    pub vulkan: Option<vulkan::VulkanSurface>,
    /// Metal: the layer presented to; none to draw only into textures.
    #[cfg(target_vendor = "apple")]
    pub metal: Option<MetalSurface>,
    /// WebGPU: the device the page acquired and the canvas presented to (WebGPU's device is asked for
    /// asynchronously, before the app starts: a WebGPU device can't be made without it).
    #[cfg(target_family = "wasm")]
    pub webgpu: Option<WebGpuSurface>,
    /// (stage 19) Direct3D 11: the window presented to; none to draw only into textures.
    #[cfg(windows)]
    pub d3d11: Option<d3d11::D3D11Surface>,
    /// (stage 20) OpenGL ES 3 / WebGL 2 (kompoz-gpu-gles): the window or canvas presented to; none to draw only into
    /// textures.
    #[cfg(any(target_os = "linux", target_os = "android", target_family = "wasm"))]
    pub gles: Option<GlesSurface>,
    /// The drawable's size in pixels (asked on the thread the device draws on: the render thread's).
    pub drawable_size: Option<Box<dyn Fn() -> (i32, i32) + Send>>,
    /// A file where the pipelines' compiled shaders are kept between runs, read when the device is made and written
    /// when it has made more (Vulkan's pipeline cache); none to compile them every run.
    pub pipeline_cache: Option<PathBuf>,
    /// The window shows what is behind it where its pixels aren't opaque (Compose Desktop's `Window(transparent =
    /// true)`): presented with their alpha, premultiplied (Vulkan's composite alpha, a Metal layer not opaque, a
    /// canvas's premultiplied alpha mode); else opaque.
    pub transparent: bool,
    /// (stage 20) Only a GPU's renderer will do: a device whose driver draws on the CPU (OpenGL ES on llvmpipe,
    /// softpipe, SwiftShader) isn't made — the attempt's ([`GpuAttempt::gpu_only`]: Linux's automatic order tries
    /// OpenGL ES on a GPU before lavapipe). False (the default): what the system has. OpenGL ES's devices read it
    /// (Vulkan's and Direct3D 11's own choice of a CPU driver is [`software`]'s).
    pub gpu_only: bool,
}

/// (stage 20) What presenting with OpenGL ES 3 (through EGL) or WebGL 2 needs from the window system: data only (the
/// backend, kompoz-gpu-gles, makes its EGL surface or WebGL context of it on the render thread, where the device is).
/// The platform keeps what the handles point to alive while the device lives (the app core lets the device go
/// before the window).
#[cfg(any(target_os = "linux", target_os = "android", target_family = "wasm"))]
pub struct GlesSurface {
    pub window: GlesWindow,
    /// Whether the window shows what is behind it now, where that changes while the app runs (a Wayland window with
    /// a native layer under it, Android's KompozView with an external surface behind it): asked before each frame,
    /// the frame's alpha presented as it is (premultiplied) while it says so, else made opaque. None: the device's
    /// `Surface::transparent` for good (as Vulkan's `VulkanSurface::transparent`).
    pub transparent: Option<Box<dyn Fn() -> bool + Send>>,
}

/// The window an OpenGL ES device presents to, by window system.
#[cfg(any(target_os = "linux", target_os = "android", target_family = "wasm"))]
pub enum GlesWindow {
    /// libwayland's `wl_display *` and the window's `wl_surface *` (EGL's Wayland platform: a `wl_egl_window` is made
    /// for it).
    Wayland { display: usize, surface: usize },
    /// Xlib's `Display *` (XInitThreads'd), the window's XID and its visual's id (EGL's X11 platform: the EGL
    /// configuration of that visual, a transparent window's 32-bit one with its alpha).
    X11 { display: usize, window: u64, visual: u64 },
    /// Android's `ANativeWindow *` now (0: none while the app is in the background), asked as the surface is made and
    /// before each frame: another one's surface made again (as Vulkan's `native_window`).
    Android(Box<dyn Fn() -> usize + Send>),
    /// The `<canvas>`'s handle in the web glue's table (its `webgl2` context made by the device).
    Canvas(u32),
}

/// What presenting with Metal needs from the window system: the view's `CAMetalLayer`, which the device configures
/// (its device, BGRA8, not only a framebuffer: the renderer copies from its drawables) and takes its drawables from
/// each frame.
#[cfg(target_vendor = "apple")]
pub struct MetalSurface {
    /// The `CAMetalLayer *` (an Objective-C object); the platform keeps a reference to it for as long as the device
    /// lives (its view's). Sent to the render thread, where the device is made (see `metal`'s `Send`).
    pub layer: std::ptr::NonNull<std::ffi::c_void>,
}

/// (stage 17 V7) What shows a window's frames instead of its swapchain while it says so (Windows' DirectComposition
/// while a native layer is under the window's content: the frames a premultiplied visual over the layer's). Each
/// frame is drawn into a target the sink shares with the device (on the same adapter) or into one of the device's
/// own read back, the GPU waited for, then handed over. Asked on the render thread.
pub trait FrameSink: Send {
    /// Whether frames go to it now (else to the swapchain).
    fn active(&mut self) -> bool;
    /// Textures it shares for frames `width` × `height` (premultiplied; BGRA where `bgra`, else RGBA) where the
    /// renderer's adapter is `luid` (none: not shareable): NT handles of Direct3D 11 textures the renderer draws
    /// into; none: the frames are read back ([`show_pixels`](FrameSink::show_pixels)).
    fn shared_targets(&mut self, luid: Option<[u8; 8]>, width: i32, height: i32, bgra: bool) -> Vec<usize>;
    /// The frame drawn into shared target `index` shown (the GPU done with it).
    fn show_shared(&mut self, index: usize);
    /// A frame read back shown (RGBA, premultiplied, `width` × 4 bytes a row).
    fn show_pixels(&mut self, width: i32, height: i32, rgba: &[u8]);
    /// The swapchain presented again (frames back to it, after the sink's): what the sink showed let go of.
    fn swapchain_presented(&mut self) {}
    /// (stage 20) Every frame goes to it, from the device's start: the window has no swapchain of the device's
    /// (Windows' transparent window, shown through DirectComposition alone). Asked as the device is made.
    fn only(&mut self) -> bool {
        false
    }
}

/// (stage 18) A buffer of another API's a device draws into ([`Device::import_target`]): a native video layer's.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ExternalTarget {
    /// An Android `AHardwareBuffer *` allocated for GPU color output (RGBA8, RGBA16F, RGBA1010102).
    HardwareBuffer(usize),
    /// A shared Direct3D 11 texture's NT handle (a render target on the device's adapter).
    D3D11(usize),
}

/// A size two threads share (the platform's window, the render thread's device): px, set by the one, read by the
/// other — a window's drawable size, as `Surface::drawable_size` reads it.
#[derive(Clone, Debug)]
pub struct SharedSize(Arc<std::sync::atomic::AtomicU64>);

impl SharedSize {
    pub fn new(size: (i32, i32)) -> SharedSize {
        SharedSize(Arc::new(std::sync::atomic::AtomicU64::new(SharedSize::pack(size))))
    }

    fn pack((w, h): (i32, i32)) -> u64 {
        ((w as u32 as u64) << 32) | h as u32 as u64
    }

    pub fn get(&self) -> (i32, i32) {
        let v = self.0.load(std::sync::atomic::Ordering::Acquire);
        ((v >> 32) as u32 as i32, v as u32 as i32)
    }

    pub fn set(&self, size: (i32, i32)) {
        self.0.store(SharedSize::pack(size), std::sync::atomic::Ordering::Release);
    }
}

impl Default for SharedSize {
    fn default() -> SharedSize {
        SharedSize::new((0, 0))
    }
}

/// What WebGPU needs from the page, as handles of the web platform's JavaScript glue (its table of the page's
/// objects): the `GPUDevice` the page asked for before the app started, and the canvas presented to.
#[cfg(target_family = "wasm")]
pub struct WebGpuSurface {
    /// The `GPUDevice`'s handle (its adapter's features and limits are the device's).
    pub device: u32,
    /// The `<canvas>`'s handle (its `webgpu` context configured by the device); none to draw only into textures.
    pub canvas: Option<u32>,
}

/// How a frame for an HDR display is encoded for its swapchain (the renderer's [`present_hdr`]
/// (crate::Renderer::present_hdr) writes it; the device's swapchain is in the color space that reads it so).
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum HdrEncoding {
    /// scRGB: linear BT.709, 1.0 = 80 cd/m² (Vulkan's EXTENDED_SRGB_LINEAR in a half-float swapchain: Windows').
    ScRgb,
    /// Linear BT.709, 1.0 = SDR white (Apple's EDR: an extended linear sRGB layer; Android's extended sRGB).
    ExtendedLinear,
    /// HDR10: BT.2020's primaries, PQ of cd/m² (Vulkan's HDR10_ST2084 in a 10-bit swapchain).
    Pq,
    /// Extended sRGB as it is drawn (1.0 = SDR white, sRGB's curve past 1): the web's half-float canvas with
    /// extended tone mapping.
    ExtendedSrgb,
    /// No HDR, a wide gamut: Display P3 with sRGB's curve in 8 bits (Vulkan's DISPLAY_P3_NONLINEAR, a Display P3 layer
    /// or canvas). Never among [`Device::hdr_encodings`]: [`Device::shows_display_p3`] tells.
    DisplayP3,
}

impl HdrEncoding {
    /// Whether it shows HDR (all but Display P3).
    pub fn is_hdr(self) -> bool {
        self != HdrEncoding::DisplayP3
    }
}

/// The HDR encodings a window's surface can be shown in ([`Device::hdr_encodings`]), best first.
pub type HdrEncodings = Vec<HdrEncoding>;

/// A pass's time in a [`GpuFrameTime`]: what it drew into ([`pass_label`]) and how long it took.
#[derive(Clone, PartialEq, Debug, Default)]
pub struct GpuPassTime {
    pub label: String,
    pub ms: f64,
}

/// The GPU's time for a frame ([`Device::set_gpu_timing`]): what it was busy with, its passes' times together (not
/// the waits between its submits), and each pass's, named by what it draws into ("window", "1080x2400",
/// "2048x2048 R16F"), or "copy WxH", "mipmaps WxH".
#[derive(Clone, PartialEq, Debug, Default)]
pub struct GpuFrameTime {
    pub ms: f64,
    pub passes: Vec<GpuPassTime>,
}

/// A pass's name in a [`GpuFrameTime`].
pub fn pass_label(width: i32, height: i32, format: Format, window: bool) -> String {
    if window {
        return "window".to_string();
    }
    let suffix = match format {
        Format::Rgba8 => "",
        Format::Bgra8 => " BGRA8",
        Format::R16f => " R16F",
        Format::Rgba32f => " RGBA32F",
        Format::Rgba16f => " RGBA16F",
        Format::R8 => " R8",
        Format::Rg8 => " RG8",
        Format::R16 => " R16",
        Format::Rg16 => " RG16",
        Format::Rgb10a2 => " RGB10A2",
    };
    format!("{width}x{height}{suffix}")
}

static LOGGER: RwLock<Option<fn(&str)>> = RwLock::new(None);

/// Where the hardware layer's messages go (stderr until the platform says).
pub fn set_logger(logger: Option<fn(&str)>) {
    *LOGGER.write().unwrap_or_else(|e| e.into_inner()) = logger;
}

/// A message of the hardware layer's.
pub fn log(message: &str) {
    match *LOGGER.read().unwrap_or_else(|e| e.into_inner()) {
        Some(logger) => logger(message),
        None => eprintln!("{message}"),
    }
}

/// Whether the environment variable is set to 1.
pub fn env_is_one(name: &str) -> bool {
    kompoz_runtime::environment::flag(name)
}

/// `KOMPOZ_GPU_REQUIRED=1`: no device is a failure (CI), not a reason to skip.
pub fn gpu_required() -> bool {
    env_is_one("KOMPOZ_GPU_REQUIRED")
}

/// Which GPU the devices made from here on draw on where there are two (Skiko's `skiko.gpu.priority`): the one the
/// screen is on where Linux tells (its firmware's VGA device), else an integrated one ([`Auto`](GpuPriority::Auto)); an
/// integrated one ([`Integrated`](GpuPriority::Integrated)); a discrete one, else an integrated one
/// ([`Discrete`](GpuPriority::Discrete)). `KOMPOZ_GPU_DEVICE` names one instead.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Default)]
pub enum GpuPriority {
    #[default]
    Auto,
    Integrated,
    Discrete,
}

static GPU_PRIORITY: std::sync::atomic::AtomicU8 = std::sync::atomic::AtomicU8::new(0);

/// The GPU the devices made from here on draw on (the app's, set as it starts).
pub fn set_gpu_priority(priority: GpuPriority) {
    GPU_PRIORITY.store(priority as u8, std::sync::atomic::Ordering::Relaxed);
}

/// The GPU the devices made from here on draw on.
pub fn gpu_priority() -> GpuPriority {
    match GPU_PRIORITY.load(std::sync::atomic::Ordering::Relaxed) {
        1 => GpuPriority::Integrated,
        2 => GpuPriority::Discrete,
        _ => GpuPriority::Auto,
    }
}

pub mod choice;
pub use choice::{
    DriverBlock, GpuAttempt, GpuBackend, GpuFallback, blocked, gpu_plan, not_here, platform_auto_order, set_software,
    software,
};

/// The hardware layer: one per window (or none, drawing only into textures), used from the thread that made it.
pub trait Device {
    fn backend(&self) -> Backend;
    fn device_name(&self) -> String;
    /// Errors the API's validation reported so far (with `KOMPOZ_GPU_VALIDATION=1`; tests want none).
    fn validation_errors(&self) -> u32 {
        0
    }
    /// In clip space y goes up (Metal, WebGPU) or down (Vulkan): the renderer flips its projection for the second.
    fn clip_y_down(&self) -> bool;
    /// (stage 19) The device is gone for good (Direct3D's device removed: a driver's reset — TDR —, update or
    /// crash): the app makes another (and everything it had on this one). Asked after each frame.
    fn device_lost(&self) -> bool {
        false
    }

    /// A texture (its texels undefined until uploaded or drawn); none if there is no memory for it.
    fn create_texture(&mut self, width: i32, height: i32, format: Format, usage: TextureUsage) -> Option<Texture>;
    /// The most texels a 2D texture has each way (Vulkan's `maxImageDimension2D`, Metal's GPU family's, WebGPU's
    /// `maxTextureDimension2D`): the renderer draws into a bitmap bigger than that, and draws one, in tiles. 8192 by
    /// default (WebGPU's least, Metal's oldest GPUs').
    fn max_texture_dimension(&self) -> i32 {
        8192
    }
    /// A pipeline; none if the driver couldn't make it.
    fn create_pipeline(&mut self, desc: &PipelineDesc<'_>) -> Option<Pipeline>;
    /// What makes pipelines on another thread while this one goes on, where the API can (Vulkan).
    fn pipeline_factory(&self) -> Option<Arc<dyn PipelineFactory>> {
        None
    }
    /// The format the swapchain's images have (pipelines drawing into them are made for it).
    fn swapchain_format(&self) -> Format;

    /// Starts a frame (waiting for the GPU to be done with the one before the last). Calls below need a frame begun.
    fn begin_frame(&mut self);
    /// The image presented at the end of the frame, at the drawable's size (turned: see
    /// [`swapchain_turns`](Device::swapchain_turns)); none if there is nothing to present to now (minimized, the
    /// surface lost, or no window).
    fn swapchain_texture(&mut self) -> Option<TextureId>;
    /// How many quarter turns (clockwise) the window's content is drawn turned by into the swapchain's images, which
    /// are then the display's own way up (as wide as the drawable is high for an odd number): where the system
    /// leaves turning to the app, so that the compositor doesn't turn every frame (Android's Vulkan, the screen
    /// turned from its natural way up).
    fn swapchain_turns(&self) -> i32 {
        0
    }
    /// How many frames ago the swapchain image [`swapchain_texture`](Device::swapchain_texture) gave was last
    /// presented, holding what was drawn into it then (1: the frame before; drawn over where things have changed
    /// since, as Android's renderer does with a buffer's age); 0 if what it holds isn't known (a new one, or a
    /// platform that doesn't keep it): all of it drawn over.
    fn swapchain_age(&self) -> i32 {
        0
    }
    /// The window's native window went away or is another (Vulkan's `VulkanSurface::native_window` tells which),
    /// between frames: what was made for the old one is let go of now, as the platform must before the system takes
    /// it (Android's surfaceDestroyed), not at the next frame.
    fn surface_changed(&mut self) {}
    /// `data` copied into this frame's memory (at a multiple of `alignment`, 16 at least), for [`draw`](Device::draw);
    /// none if there is no memory for it.
    fn write_frame_data(&mut self, data: &[u8], alignment: usize) -> Option<BufferRef>;
    /// Texels (in the texture's format, RGBA8 for `Bgra8` as [`read_pixels`](Device::read_pixels) gives them back;
    /// `row_bytes` apart) into part of a texture; outside passes.
    fn upload(&mut self, texture: TextureId, region: IRect, pixels: &[u8], row_bytes: usize);
    /// Draws into `target` (cleared first if `clear`), sampling `reads` (each read before by what was drawn into
    /// it). A pass starts with nothing bound: its pipeline, uniforms and textures are set in it (as Metal's and
    /// WebGPU's encoders have them). With `area`, it draws only there (its scissor stays within it): the rest of the
    /// target is kept as it was, and a clear may leave it so; a tiling GPU then loads and stores only that part
    /// (Vulkan's render area).
    fn begin_pass(&mut self, target: TextureId, clear: Option<ClearColor>, reads: &[TextureId], area: Option<IRect>);
    fn set_pipeline(&mut self, pipeline: PipelineId);
    fn set_scissor(&mut self, rect: IRect);
    /// Up to [`MAX_UNIFORMS`] bytes (a multiple of 4) both shader stages see.
    fn set_uniforms(&mut self, data: &[u8]);
    fn set_texture(&mut self, slot: usize, texture: TextureId, sampler: Sampler);
    /// `instance_count` instances of `vertex_count` vertices (triangles), their attributes from `instances`.
    fn draw(&mut self, instances: Option<BufferRef>, vertex_count: u32, instance_count: u32);
    fn end_pass(&mut self);
    /// A mipmapped texture's smaller copies, each from the one before (filtered), after its pixels are uploaded;
    /// outside passes.
    fn generate_mipmaps(&mut self, texture: TextureId);
    /// What `texture` holds no longer matters: its next pass that doesn't clear needn't load it, a tiling GPU's
    /// cheapest start (Vulkan's and Metal's "don't care"; WebGPU, which has none, clears). For a pass that draws over
    /// all of it; outside passes.
    fn discard(&mut self, texture: TextureId) {
        let _ = texture;
    }
    /// The frame the page shows in `source` — a handle of the web glue's table (kompoz-web): a `<video>` — copied
    /// into `texture` (RGBA8, a render target, the source's size), premultiplied, now: ahead of what the frame
    /// recorded so far; outside passes. Only WebGPU can (`copyExternalImageToTexture`): false elsewhere, and where
    /// the source has no frame to give.
    fn copy_external_image(&mut self, source: u32, texture: TextureId) -> bool {
        let _ = (source, texture);
        false
    }
    /// (stage 17 V7) A buffer of another API's (a decoder's frame: [`ExternalImage`]) as textures of its planes
    /// sampled where it is (a dmabuf, an `AHardwareBuffer`, a shared D3D11 texture, an `IOSurface`: imported, never
    /// copied; (stage 20) a frame in CUDA's memory: copied by CUDA, inside the GPU, into images of the device's own),
    /// in its plane order (RGB: one), each at least its plane's size, usable in this frame; none where this device
    /// can't import that kind of buffer (or this one: nothing is drawn of it then). A pooled buffer's import
    /// (its `buffer_id`) is kept for when its owner hands it over again. Buffers in the app's memory
    /// (`ExternalBuffer::Planes`) and the web's are a renderer plug-in's to upload or copy, not this. Outside passes.
    fn import_external(&mut self, frame: &ExternalImage<'_>) -> Option<Vec<TextureId>> {
        let _ = frame;
        None
    }
    /// (stage 17 V7) The sampler YCbCr conversion an imported texture is sampled through (an Android decoder's
    /// buffer of an opaque format: its samples (Cr, Y, Cb), chroma reconstructed by the sampler), by the key a
    /// pipeline for it names ([`PipelineDesc::ycbcr_layout`]); none for a plain texture.
    fn sampler_conversion(&self, texture: TextureId) -> Option<u64> {
        let _ = texture;
        None
    }
    /// Whether textures of `format` can be made and sampled here (all of them but where the API makes some optional:
    /// WebGPU's 16-bit normalized ones).
    fn supports_format(&self, format: Format) -> bool {
        let _ = format;
        true
    }
    /// (stage 17 V7) The HDR encodings the window's surface offers (Vulkan's swapchain color spaces, Metal's EDR,
    /// the web's extended canvas), best first; none where it has none (or there is no window).
    fn hdr_encodings(&self) -> HdrEncodings {
        Vec::new()
    }
    /// Whether the window's surface can be shown in Display P3 ([`HdrEncoding::DisplayP3`]).
    fn shows_display_p3(&self) -> bool {
        false
    }
    /// Shows the window in `encoding`'s HDR color space from the next frame (its swapchain made again in it; HDR10's
    /// told `metadata`, the content's mastering display and light levels where known), or SDR (none); false if it
    /// can't (the window stays as it was). The swapchain's format is then that encoding's
    /// ([`swapchain_format`](Device::swapchain_format)).
    fn set_hdr_output(&mut self, encoding: Option<HdrEncoding>, metadata: Option<HdrMetadata>) -> bool {
        let _ = metadata;
        encoding.is_none()
    }
    /// The HDR encoding the window is shown in now (none: SDR).
    fn hdr_output(&self) -> Option<HdrEncoding> {
        None
    }
    /// The dmabufs [`import_external`](Device::import_external) takes: (DRM fourcc, modifier) pairs, what a
    /// decoder is asked to give (Linux's: GStreamer's `drm-format` caps); empty where it takes none.
    fn dmabuf_formats(&self) -> Vec<(u32, u64)> {
        Vec::new()
    }
    /// Its GPU's DRM render node (major, minor), where it has one (Linux): the device whose decoders' dmabufs it
    /// imports.
    fn drm_render_node(&self) -> Option<(i64, i64)> {
        None
    }
    /// Its GPU's adapter LUID where it imports shared Direct3D 11 textures (Windows): a decoder's device on that
    /// adapter shares its frames with it.
    fn d3d11_adapter_luid(&self) -> Option<[u8; 8]> {
        None
    }
    /// Whether it imports Android's hardware buffers (`AHardwareBuffer`s of any decoder format).
    fn imports_hardware_buffers(&self) -> bool {
        false
    }
    /// (stage 20) Its GPU's UUID where it takes frames in CUDA's memory (`ExternalBuffer::Cuda`: copied by CUDA into
    /// images it exports to it; Linux's Vulkan): a CUDA decoder on that GPU hands its frames over so.
    fn cuda_device_uuid(&self) -> Option<[u8; 16]> {
        None
    }
    /// Keeps `object` until the GPU is done with what was recorded so far, then drops it (a video frame the frame
    /// sampled: its buffer goes back to its decoder then, not before).
    fn keep_until_done(&mut self, object: Box<dyn std::any::Any>);
    /// Part of one texture into another of the same format, at (x, y); outside passes.
    fn copy_texture(&mut self, source: TextureId, region: IRect, destination: TextureId, x: i32, y: i32);
    /// A texture's pixels (RGBA8 for `Rgba8` and `Bgra8`, else its own format's texels: half floats for `Rgba16f`;
    /// the top row first, rows packed), waiting for what was drawn into it so far; outside passes. Only where the
    /// API can wait for the GPU ([`reads_pixels_at_once`](Device::reads_pixels_at_once): Vulkan, Metal); a backend
    /// that can't (WebGPU, whose buffers map asynchronously) has none to give here (empty): it reads them with
    /// [`read_pixels_async`](Device::read_pixels_async).
    fn read_pixels(&mut self, texture: TextureId, region: IRect) -> Vec<u8>;
    /// Whether [`read_pixels`](Device::read_pixels) gives the pixels (the API can wait for the GPU): all but
    /// WebGPU's.
    fn reads_pixels_at_once(&self) -> bool {
        true
    }
    /// A texture's pixels as [`read_pixels`](Device::read_pixels) gives them, handed to `done` once the GPU has them
    /// (what was drawn into it so far); outside passes, on any backend. `done` runs on this thread: at once where
    /// the API can wait (the default: [`read_pixels`](Device::read_pixels)), else later, from the platform's loop,
    /// when the copy's buffer is mapped (WebGPU's `mapAsync`), after the frame's work is submitted; empty if the
    /// device went away meanwhile.
    fn read_pixels_async(&mut self, texture: TextureId, region: IRect, done: Box<dyn FnOnce(Vec<u8>)>) {
        done(self.read_pixels(texture, region));
    }
    /// Submits the frame, and shows the swapchain image if `present` (and it was asked for).
    fn end_frame(&mut self, present: bool);
    /// Times the GPU's work from the next frame on (or no longer), where the API can (Vulkan's timestamps); false if
    /// it can't.
    fn set_gpu_timing(&mut self, on: bool) -> bool {
        let _ = on;
        false
    }
    /// The frames timed (that drew something) whose GPU work is done since the last call, oldest first: a frame or
    /// two after their [`end_frame`](Device::end_frame).
    fn take_gpu_times(&mut self) -> Vec<GpuFrameTime> {
        Vec::new()
    }
    /// (stage 18) A buffer of another API's ([`ExternalTarget`]: a native video layer's) as a render target `width` ×
    /// `height` of `format` (its own format, which the buffer was allocated in), the same texture each time it is
    /// drawn into until [`forget_target`](Device::forget_target); none where the device can't import it (Vulkan
    /// imports Android's hardware buffers and Windows' shared Direct3D 11 textures).
    fn import_target(&mut self, target: ExternalTarget, width: i32, height: i32, format: Format) -> Option<TextureId> {
        let _ = (target, width, height, format);
        None
    }
    /// An imported target let go of (waits for the GPU to be done with it).
    fn forget_target(&mut self, texture: TextureId) {
        let _ = texture;
    }
    /// What was drawn into an imported target handed to its API (its queue's ownership released); outside passes,
    /// before [`end_frame`](Device::end_frame). Its API reads it once the frame's work is done
    /// ([`wait_idle`](Device::wait_idle)).
    fn release_target(&mut self, texture: TextureId) {
        let _ = texture;
    }
    /// Waits for the GPU to finish everything (before resources it uses go).
    fn wait_idle(&mut self);
}

/// A device for `backend` presenting to `surface`; why not if this system can't have one, or this build has no such
/// backend ([`has_backend`]: each target has its own API's only, and those registered: [`register_backend`]).
pub fn create(backend: Backend, surface: Surface) -> Result<Box<dyn Device>, String> {
    let _timer = kompoz_runtime::timing::start(kompoz_runtime::timing::Part::Device);
    #[cfg(not(any(target_family = "wasm", target_vendor = "apple")))]
    if backend == Backend::Vulkan {
        return Ok(Box::new(vulkan::VulkanDevice::new(surface)?));
    }
    #[cfg(target_vendor = "apple")]
    if backend == Backend::Metal {
        return Ok(Box::new(metal::MetalDevice::new(surface)?));
    }
    #[cfg(target_family = "wasm")]
    if backend == Backend::WebGpu {
        return Ok(Box::new(webgpu::WebGpuDevice::new(surface)?));
    }
    #[cfg(windows)]
    if backend == Backend::D3D11 {
        return Ok(Box::new(d3d11::D3D11Device::new(surface)?));
    }
    // (stage 20) A backend another crate registered (kompoz-gpu-gles').
    if let Some(factory) = registered(backend) {
        return (factory.create)(surface);
    }
    drop(surface);
    Err(format!("this build of KompozR has no {} backend", backend.name()))
}

// (A window's surface goes to the render thread, where its device is made.)
const _: fn() = || {
    fn send<T: Send>() {}
    send::<Surface>();
};

#[cfg(test)]
mod tests {
    #[test]
    fn a_shared_size_is_what_was_set_last() {
        let size = SharedSize::new((1, 1));
        let other = size.clone();
        std::thread::spawn(move || other.set((1920, -3))).join().unwrap();
        assert_eq!(size.get(), (1920, -3));
        assert_eq!(SharedSize::default().get(), (0, 0));
    }

    use super::*;

    #[test]
    fn formats_and_usages_are_as_cpp() {
        let sizes =
            [Format::Rgba8, Format::Bgra8, Format::R16f, Format::Rgba32f, Format::Rgba16f].map(Format::bytes_per_texel);
        assert_eq!(sizes, [4, 4, 2, 16, 8]);
        let usage = TextureUsage::SAMPLED | TextureUsage::MIPMAPPED;
        assert!(usage.contains(TextureUsage::SAMPLED) && usage.contains(TextureUsage::MIPMAPPED));
        assert!(!usage.contains(TextureUsage::RENDER_TARGET));
        assert_eq!(usage, TextureUsage::MIPMAPPED.union(TextureUsage::SAMPLED));
        assert_eq!(BlendState::default(), BlendState::SRC_OVER);
        assert_eq!(BlendState::OFF, BlendState { enabled: false, ..BlendState::default() });
        assert!(
            IRect::new(1, 2, 0, 5).is_empty()
                && IRect::new(1, 2, 3, -1).is_empty()
                && !IRect::new(0, 0, 1, 1).is_empty()
        );
    }

    #[test]
    fn each_target_has_its_own_backend() {
        let native = NATIVE_BACKEND;
        assert_eq!(native, if cfg!(target_os = "linux") { Backend::Vulkan } else { native });
        assert_eq!(has_backend(Backend::Metal), cfg!(target_vendor = "apple"));
        assert_eq!(has_backend(Backend::WebGpu), cfg!(target_family = "wasm"));
        for missing in [Backend::Vulkan, Backend::Metal, Backend::WebGpu].into_iter().filter(|&b| !has_backend(b)) {
            let why = create(missing, Surface::default()).err().unwrap();
            assert_eq!(why, format!("this build of KompozR has no {} backend", missing.name()));
        }
        // (OpenGL ES is kompoz-gpu-gles': not here until it registers.)
        if registered(Backend::Gles).is_none() {
            assert!(!has_backend(Backend::Gles));
            let why = create(Backend::Gles, Surface::default()).err().unwrap();
            assert_eq!(why, "this build of KompozR has no gles backend");
        }
        for name in ["gles", "OpenGLES", "webgl2"] {
            assert_eq!(Backend::from_name(name), Some(Backend::Gles));
        }
    }

    #[test]
    fn passes_are_named_by_their_targets() {
        assert_eq!(pass_label(1080, 2400, Format::Rgba8, false), "1080x2400");
        assert_eq!(pass_label(2048, 2048, Format::R16f, false), "2048x2048 R16F");
        assert_eq!(pass_label(4, 4, Format::Bgra8, false), "4x4 BGRA8");
        assert_eq!(pass_label(4, 4, Format::Rgba32f, false), "4x4 RGBA32F");
        assert_eq!(pass_label(4, 4, Format::Rgba16f, false), "4x4 RGBA16F");
        assert_eq!(pass_label(4, 4, Format::Bgra8, true), "window");
    }

    #[test]
    fn handles_let_go_of_go_back_to_their_device() {
        let retired = Arc::new(RetiredQueue::default());
        let id = TextureId::new(3, 7, 640, 480, Format::Rgba16f);
        let texture = Texture::new(id, retired.clone());
        assert_eq!((texture.width(), texture.height(), texture.format()), (640, 480, Format::Rgba16f));
        assert_eq!(texture.id().bounds(), IRect::new(0, 0, 640, 480));
        let pipeline = Pipeline::new(PipelineId::new(0xdead_beef), retired.clone());
        assert!(retired.take().is_empty());
        drop(texture);
        // (Pipelines go from any thread: they are made on others.)
        std::thread::spawn(move || drop(pipeline)).join().unwrap();
        assert_eq!(retired.take(), [Retired::Texture(id), Retired::Pipeline(PipelineId::new(0xdead_beef))]);
        assert!(retired.take().is_empty());
    }
}
