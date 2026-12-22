//! A buffer of another API's a GPU device imports where it is (stage 20: the core's part of what was
//! kompoz-graphics' `video` module; decoded video frames themselves are the kompoz-video library's, which re-exports
//! these under their video names): its pixels' layout ([`PlanarFormat`]: YCbCr in one to three planes or RGB),
//! where they are ([`ExternalBuffer`]: the app's memory, a dmabuf, an `AHardwareBuffer`, a shared D3D11 texture, an
//! `IOSurface`, a page's element, a CUDA device's memory), what a device is handed to import ([`ExternalImage`]), and
//! what the GPU imports (said by the renderer once its device is made: [`ExternalImports`]).

use std::fmt;

/// A buffer as a device imports it ([`ExternalBuffer`] and what it holds): `width` × `height` (plane 0's samples)
/// of `format`, `buffer_id` the decoder's buffer it is when it reuses a pool of them (a device imports each of those
/// once and keeps the import while the buffer is handed over again).
#[derive(Clone, Copy, Debug)]
pub struct ExternalImage<'a> {
    pub width: i32,
    pub height: i32,
    pub format: PlanarFormat,
    pub buffer: &'a ExternalBuffer,
    pub buffer_id: Option<u64>,
}

/// How a frame's pixels are laid out (a decoded video frame's: kompoz-video's `GpuVideoFrame::format`, which calls
/// it `VideoPixelFormat`).
///
/// YCbCr 4:2:0 in two planes (luma, then interleaved Cb Cr at half the width and height): `Nv12` 8 bits; `P010`,
/// `P012`, `P016` 10, 12 and 16 bits in 16-bit containers, the value in their high bits (Microsoft's P010; VA-API's,
/// MediaCodec's, AVFoundation's x420/xf20 are this layout).
///
/// YCbCr in three planes (luma, Cb, Cr), as software decoders give them (KompozR's own AV1, VP8/VP9 and Theora
/// decoders: see kompoz-video's `software`; FFmpeg's yuv4xxp formats, GStreamer's I420/Y42B/Y444): 8 bits a sample, or 10 and 12
/// bits in the low bits of 16-bit little-endian containers (FFmpeg's `…p10le`/`…p12le`, GStreamer's `…_10LE`/`…_12LE`),
/// chroma
/// - at half the width and height (4:2:0): `I420`, `I010`, `I012`;
/// - at half the width (4:2:2): `I422`, `I210`, `I212`;
/// - at the full size (4:4:4): `I444`, `I410`, `I412`;
/// - at half the height (4:4:0, VP9's): `I440`, `I440_10`, `I440_12`.
///
/// RGB coded in planes (VP9's sRGB, AV1's and H.273's identity matrix: G, B and R in the luma, Cb and Cr planes; FFmpeg's
/// gbrp) is a 4:4:4 format whose colour says `YCbCrMatrix::Identity` (kompoz-video's). Luma alone (AV1's monochrome; FFmpeg's gray):
/// `Gray8`, `Gray10`, `Gray12` in one plane, its chroma neutral (grey); (stage 18) `Gray16`: 16 bits (GStreamer's
/// GRAY16_LE, a 16-bit greyscale picture's).
///
/// RGB in one plane: `Bgra8`, `Rgba8`, `Rgb10a2` (10 bits a color, Vulkan's A2B10G10R10, Metal's RGB10A2), `Rgba16f`
/// (half floats, linear: what an HDR decoder may give, Windows' scRGB).
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum PlanarFormat {
    Nv12,
    P010,
    P012,
    P016,
    I420,
    I010,
    I012,
    I422,
    I210,
    I212,
    I444,
    I410,
    I412,
    I440,
    I440_10,
    I440_12,
    Gray8,
    Gray10,
    Gray12,
    Gray16,
    Bgra8,
    Rgba8,
    Rgb10a2,
    Rgba16f,
}

impl PlanarFormat {
    /// Every format.
    pub const ALL: [PlanarFormat; 24] = {
        use PlanarFormat::*;
        [
            Nv12, P010, P012, P016, I420, I010, I012, I422, I210, I212, I444, I410, I412, I440, I440_10, I440_12,
            Gray8, Gray10, Gray12, Gray16, Bgra8, Rgba8, Rgb10a2, Rgba16f,
        ]
    };

    /// How many planes it has.
    pub const fn planes(self) -> usize {
        use PlanarFormat::*;
        match self {
            Nv12 | P010 | P012 | P016 => 2,
            Gray8 | Gray10 | Gray12 | Gray16 | Bgra8 | Rgba8 | Rgb10a2 | Rgba16f => 1,
            I420 | I010 | I012 | I422 | I210 | I212 | I444 | I410 | I412 | I440 | I440_10 | I440_12 => 3,
        }
    }

    /// Whether its values are YCbCr (luma alone included; else RGB).
    pub const fn is_ycbcr(self) -> bool {
        !matches!(self, PlanarFormat::Bgra8 | PlanarFormat::Rgba8 | PlanarFormat::Rgb10a2 | PlanarFormat::Rgba16f)
    }

    /// Whether it is luma alone (its chroma neutral: grey).
    pub const fn is_monochrome(self) -> bool {
        matches!(self, PlanarFormat::Gray8 | PlanarFormat::Gray10 | PlanarFormat::Gray12 | PlanarFormat::Gray16)
    }

    /// How its chroma is subsampled: log2 of the factor across and down ((1, 1) 4:2:0, (1, 0) 4:2:2, (0, 0) 4:4:4,
    /// (0, 1) 4:4:0; luma alone and RGB (0, 0)).
    pub const fn chroma_shift(self) -> (u32, u32) {
        use PlanarFormat::*;
        match self {
            Nv12 | P010 | P012 | P016 | I420 | I010 | I012 => (1, 1),
            I422 | I210 | I212 => (1, 0),
            I440 | I440_10 | I440_12 => (0, 1),
            I444 | I410 | I412 | Gray8 | Gray10 | Gray12 | Gray16 | Bgra8 | Rgba8 | Rgb10a2 | Rgba16f => (0, 0),
        }
    }

    /// The bytes of one sample of a plane (a luma's or a chroma's; RGB: a pixel's).
    pub const fn sample_bytes(self) -> usize {
        use PlanarFormat::*;
        match self {
            Nv12 | I420 | I422 | I444 | I440 | Gray8 => 1,
            P010 | P012 | P016 | I010 | I012 | I210 | I212 | I410 | I412 | I440_10 | I440_12 | Gray10 | Gray12
            | Gray16 => 2,
            Rgba16f => 8,
            Bgra8 | Rgba8 | Rgb10a2 => 4,
        }
    }

    /// The bits of a sample's value (YCbCr), what a 16-bit container's value is divided by to give it: a value `v`
    /// read from the texture (0..1 of the container's range) is the code `v * scale`. `(bits, scale)`.
    pub fn code_scale(self) -> (u32, f32) {
        use PlanarFormat::*;
        match self {
            Nv12 | I420 | I422 | I444 | I440 | Gray8 => (8, 255.0),
            // (High bits: a 10-bit code c is stored as c << 6, read as c * 64 / 65535.)
            P010 => (10, 65535.0 / 64.0),
            P012 => (12, 65535.0 / 16.0),
            P016 | Gray16 => (16, 65535.0),
            // (Low bits: read as c / 65535; a 12-bit code's 4095 as 4095 / 65535.)
            I010 | I210 | I410 | I440_10 | Gray10 => (10, 65535.0),
            I012 | I212 | I412 | I440_12 | Gray12 => (12, 65535.0),
            Bgra8 | Rgba8 => (8, 255.0),
            Rgb10a2 => (10, 1023.0),
            Rgba16f => (16, 1.0),
        }
    }

    /// The size of plane `plane` of a `width` × `height` frame, in samples (subsampled chroma: rounded up).
    pub fn plane_size(self, plane: usize, width: i32, height: i32) -> (i32, i32) {
        if plane == 0 {
            return (width, height);
        }
        let (sx, sy) = self.chroma_shift();
        ((width + (1 << sx) - 1) >> sx, (height + (1 << sy) - 1) >> sy)
    }

    /// The bytes a sample of plane `plane` takes (NV12's chroma: Cb and Cr together; RGB: a pixel).
    pub fn pixel_bytes(self, plane: usize) -> usize {
        if self.is_ycbcr() { self.sample_bytes() * self.plane_channels(plane) } else { self.sample_bytes() }
    }

    /// How many values a sample of plane `plane` has (NV12's chroma: Cb and Cr together; RGB: 4).
    pub fn plane_channels(self, plane: usize) -> usize {
        if !self.is_ycbcr() {
            4
        } else if self.planes() == 2 && plane == 1 {
            2
        } else {
            1
        }
    }

    /// The format of a software decoder's planar frame: three planes (luma, Cb, Cr) whose chroma is subsampled by
    /// `shift` (log2 across and down, as [`chroma_shift`](PlanarFormat::chroma_shift)), or luma alone
    /// (`monochrome`), its samples of `bits` (8; 10 or 12 in the low bits of 16-bit containers). None for a layout
    /// no format is (another depth, a subsampling by 4).
    pub const fn planar(bits: u32, shift: (u32, u32), monochrome: bool) -> Option<PlanarFormat> {
        use PlanarFormat::*;
        Some(match (monochrome, bits, shift) {
            (true, 8, _) => Gray8,
            (true, 10, _) => Gray10,
            (true, 12, _) => Gray12,
            (true, 16, _) => Gray16,
            (false, 8, (1, 1)) => I420,
            (false, 10, (1, 1)) => I010,
            (false, 12, (1, 1)) => I012,
            (false, 8, (1, 0)) => I422,
            (false, 10, (1, 0)) => I210,
            (false, 12, (1, 0)) => I212,
            (false, 8, (0, 0)) => I444,
            (false, 10, (0, 0)) => I410,
            (false, 12, (0, 0)) => I412,
            (false, 8, (0, 1)) => I440,
            (false, 10, (0, 1)) => I440_10,
            (false, 12, (0, 1)) => I440_12,
            _ => return None,
        })
    }
}

/// One plane of a frame in memory ([`ExternalBuffer::Planes`]): where it starts in the data and how far apart its rows
/// are, in bytes.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct PlaneLayout {
    pub offset: usize,
    pub stride: usize,
}

/// One plane of a dmabuf ([`ExternalBuffer::DmaBuf`]): its file descriptor (the frame's while it lives: whoever
/// imports it duplicates it), where the plane starts in it and its rows' pitch, in bytes.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct DmaBufPlane {
    pub fd: i32,
    pub offset: u64,
    pub stride: u64,
}

/// DRM's fourcc codes (drm_fourcc.h) and modifiers a dmabuf's format is said in ([`ExternalBuffer::DmaBuf`]).
pub mod drm {
    use super::PlanarFormat;

    const fn code(s: &[u8; 4]) -> u32 {
        (s[0] as u32) | (s[1] as u32) << 8 | (s[2] as u32) << 16 | (s[3] as u32) << 24
    }
    pub const NV12: u32 = code(b"NV12");
    pub const P010: u32 = code(b"P010");
    pub const P012: u32 = code(b"P012");
    pub const P016: u32 = code(b"P016");
    pub const YUV420: u32 = code(b"YU12");
    pub const ARGB8888: u32 = code(b"AR24");
    pub const XRGB8888: u32 = code(b"XR24");
    pub const ABGR8888: u32 = code(b"AB24");
    pub const XBGR8888: u32 = code(b"XB24");
    pub const ABGR2101010: u32 = code(b"AB30");
    /// The linear (untiled) modifier.
    pub const MOD_LINEAR: u64 = 0;
    /// No modifier said (the driver's own layout: not one an importer can be told).
    pub const MOD_INVALID: u64 = 0x00ff_ffff_ffff_ffff;

    /// The fourcc of a pixel format, if a dmabuf can be in it.
    pub fn of(format: PlanarFormat) -> Option<u32> {
        Some(match format {
            PlanarFormat::Nv12 => NV12,
            PlanarFormat::P010 => P010,
            PlanarFormat::P012 => P012,
            PlanarFormat::P016 => P016,
            PlanarFormat::I420 => YUV420,
            PlanarFormat::Bgra8 => ARGB8888,
            PlanarFormat::Rgba8 => ABGR8888,
            PlanarFormat::Rgb10a2 => ABGR2101010,
            // (software decoders' layouts: never dmabufs here)
            _ => return None,
        })
    }

    /// Whether a dmabuf of fourcc `code` holds pixels of `format`.
    pub fn fits(code: u32, format: PlanarFormat) -> bool {
        matches!(
            (code, format),
            (NV12, PlanarFormat::Nv12)
                | (P010, PlanarFormat::P010)
                | (P012, PlanarFormat::P012)
                | (P016, PlanarFormat::P016)
                | (YUV420, PlanarFormat::I420)
                | (ARGB8888 | XRGB8888, PlanarFormat::Bgra8)
                | (ABGR8888 | XBGR8888, PlanarFormat::Rgba8)
                | (ABGR2101010, PlanarFormat::Rgb10a2)
        )
    }
}

/// A platform object a frame's buffer is (an `AHardwareBuffer *`, an `IOSurfaceRef`, a `CVPixelBufferRef`, a
/// shared D3D11 texture's NT `HANDLE`), referenced by the frame for as long as it lives (its `release` lets go of
/// it).
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct NativeHandle(pub usize);

/// Bytes a frame's planes are in, in the app's memory: owned (a `Vec<u8>`), or the decoder's own buffer mapped (let
/// go of — unmapped, given back — when dropped), read where they are.
pub type PlaneBytes = Box<dyn AsRef<[u8]> + Send + Sync>;

/// The memory a frame's pixels are in.
pub enum ExternalBuffer {
    /// In the app's memory (a software decoder's): `data`, its planes as `planes` say. Uploaded plane by plane and
    /// converted on the GPU (the upload the one copy: no conversion, nor a copy of its own, on the CPU).
    Planes { data: PlaneBytes, planes: Vec<PlaneLayout> },
    /// Linux's: a dmabuf (VA-API's, NVDEC's, V4L2's through GStreamer's `memory:DMABuf`), its DRM format (fourcc)
    /// and modifier, a plane each (one descriptor for all of them, or one each).
    DmaBuf { planes: Vec<DmaBufPlane>, fourcc: u32, modifier: u64 },
    /// Android's `AHardwareBuffer *` (an `AImage`'s), and the fence (a sync file) the decoder signals when it is
    /// written, if it gave one.
    AndroidHardwareBuffer { buffer: NativeHandle, fence: Option<i32> },
    /// Windows': a shared D3D11 texture's NT handle (`D3D11_RESOURCE_MISC_SHARED_NTHANDLE`), the frame written and
    /// flushed before it is handed over.
    D3D11Texture { handle: NativeHandle },
    /// Apple's: an `IOSurfaceRef` (a `CVPixelBuffer`'s, Metal-compatible).
    IoSurface { surface: NativeHandle },
    /// The web's: a page's element (a `<video>`) by its handle in the web glue's table (kompoz-web), copied on the
    /// GPU (WebGPU's `copyExternalImageToTexture`).
    Web { source: u32 },
    /// (stage 20) Linux's: a frame in a CUDA device's memory (NVIDIA's decoders', through GStreamer's
    /// `memory:CUDAMemory`), which CUDA can't hand to another API: its producer copies it, inside the GPU, into images
    /// the renderer made and exported to it ([`CudaFrame::copy_into`]), or gives its planes in memory where the
    /// renderer can't ([`CudaFrame::download`]).
    Cuda { frame: Box<dyn CudaFrame> },
}

/// (stage 20) A frame in a CUDA device's memory ([`ExternalBuffer::Cuda`]), its producer's (kompoz-media's GStreamer
/// engine: the CUDA driver API loaded at run time, never linked; the core knows only this).
pub trait CudaFrame: Send + Sync {
    /// The frame's identity, unique in the process: a renderer that drew it already (into images it keeps) draws it
    /// again without copying it again.
    fn id(&self) -> u64;
    /// The frame's planes copied into `targets` (one per plane, in plane order: memory the renderer exported to CUDA,
    /// [`CudaTarget`]), done when it returns (a copy inside the GPU, no byte of it through the CPU); false where the
    /// frame isn't on the targets' GPU or CUDA can't (nothing written then).
    fn copy_into(&self, targets: &[CudaTarget]) -> bool;
    /// The frame's planes in the app's memory (read back from the GPU: CUDA's own copy), for a renderer that can't
    /// take it where it is (another GPU's, a CPU's); none where they can't be read.
    fn download(&self) -> Option<(PlaneBytes, Vec<PlaneLayout>)>;
}

/// (stage 20) One plane's image a renderer exported to CUDA ([`CudaFrame::copy_into`]): its memory as an opaque file
/// descriptor (the renderer's while the image lives: an importer duplicates it), the bytes allocated and whether the
/// allocation is the image's own (a dedicated one: CUDA's import must say so), the image's size in samples and each
/// sample's channels and bytes a channel (1 or 2), and its GPU's UUID (only a CUDA context on that GPU can import
/// it). `id` names the image for as long as it lives (unique in the process: what an importer keeps its import by);
/// when the image goes, [`forget_cuda_target`] says so.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct CudaTarget {
    pub id: u64,
    pub device_uuid: [u8; 16],
    pub fd: i32,
    pub size: u64,
    pub dedicated: bool,
    pub width: u32,
    pub height: u32,
    pub channels: u32,
    pub channel_bytes: u32,
}

static CUDA_FORGET: std::sync::RwLock<Option<fn(u64)>> = std::sync::RwLock::new(None);

/// (stage 20) What is told when a renderer's image exported to CUDA goes ([`forget_cuda_target`]): the producer's
/// imports of it let go of (set by the producer that imports them).
pub fn set_cuda_target_forget(forget: fn(u64)) {
    *CUDA_FORGET.write().unwrap_or_else(|e| e.into_inner()) = Some(forget);
}

/// (stage 20) Says that the image exported to CUDA as `id` ([`CudaTarget::id`]) is gone (its renderer let go of it):
/// whoever imported it lets go of its import.
pub fn forget_cuda_target(id: u64) {
    let forget = *CUDA_FORGET.read().unwrap_or_else(|e| e.into_inner());
    if let Some(forget) = forget {
        forget(id);
    }
}

static CUDA_TARGET_IDS: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);

/// (stage 20) A new [`CudaTarget::id`] (and [`CudaFrame::id`]s: one counter for both), unique in the process.
pub fn next_cuda_id() -> u64 {
    CUDA_TARGET_IDS.fetch_add(1, std::sync::atomic::Ordering::Relaxed)
}

impl fmt::Debug for ExternalBuffer {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ExternalBuffer::Planes { data, planes } => {
                write!(f, "Planes({} bytes, {planes:?})", (**data).as_ref().len())
            }
            ExternalBuffer::DmaBuf { planes, fourcc, modifier } => {
                write!(f, "DmaBuf({planes:?}, {fourcc:#x}, {modifier:#x})")
            }
            ExternalBuffer::AndroidHardwareBuffer { buffer, fence } => {
                write!(f, "AHardwareBuffer({buffer:?}, {fence:?})")
            }
            ExternalBuffer::D3D11Texture { handle } => write!(f, "D3D11Texture({handle:?})"),
            ExternalBuffer::IoSurface { surface } => write!(f, "IoSurface({surface:?})"),
            ExternalBuffer::Web { source } => write!(f, "Web({source})"),
            ExternalBuffer::Cuda { frame } => write!(f, "Cuda({})", frame.id()),
        }
    }
}

/// What the GPU that draws video can take of decoders' buffers where they are, said by the renderer once its device
/// is made: what the platform's engines ask their decoders for (Linux: dmabufs of these DRM formats and modifiers,
/// from decoders on that DRM render node). Empty until a renderer says (headless, or before the first window): the
/// engines then ask for frames in memory.
#[derive(Clone, Default, Debug, PartialEq, Eq)]
pub struct ExternalImports {
    /// (DRM fourcc, modifier) pairs.
    pub dmabuf_formats: Vec<(u32, u64)>,
    /// The GPU's DRM render node (major, minor).
    pub drm_render_node: Option<(i64, i64)>,
    /// The GPU's adapter LUID (Windows: a decoder's Direct3D 11 device on that adapter shares its textures with
    /// it), where the renderer imports shared Direct3D 11 textures.
    pub d3d11_adapter_luid: Option<[u8; 8]>,
    /// The renderer imports Android's hardware buffers (a decoder's, through an ImageReader).
    pub android_hardware_buffers: bool,
    /// (stage 20) The GPU's UUID (VkPhysicalDeviceIDProperties' `deviceUUID`, CUDA's `cuDeviceGetUuid`) where the
    /// renderer exports images to CUDA (Linux: [`ExternalBuffer::Cuda`]): a CUDA decoder on that GPU hands its frames
    /// over in CUDA's memory, copied into them inside the GPU.
    pub cuda_device_uuid: Option<[u8; 16]>,
}

static IMPORT_FAILED: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// Says that a renderer couldn't import a decoder's buffer it was handed (its format, or the driver): the engines
/// then give frames another way (Android's: drawn into memory), for good.
pub fn report_import_failure() {
    IMPORT_FAILED.store(true, std::sync::atomic::Ordering::Release);
}

/// Whether a renderer couldn't import a decoder's buffer (see [`report_import_failure`]).
pub fn import_failed() -> bool {
    IMPORT_FAILED.load(std::sync::atomic::Ordering::Acquire)
}

static IMPORTS: std::sync::RwLock<Option<ExternalImports>> = std::sync::RwLock::new(None);

/// Says what the GPU drawing video imports (the renderer's, when its device is made).
pub fn set_external_imports(imports: ExternalImports) {
    *IMPORTS.write().unwrap_or_else(|e| e.into_inner()) = Some(imports);
}

/// What the GPU drawing video imports, as its renderer said (empty before).
pub fn external_imports() -> ExternalImports {
    IMPORTS.read().unwrap_or_else(|e| e.into_inner()).clone().unwrap_or_default()
}
