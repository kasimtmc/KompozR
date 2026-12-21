//! (stage 20) NVIDIA's decoders' frames where they are: GStreamer's `nvh264dec`, `nvh265dec`, `nvav1dec`,
//! `nvvp9dec`… give their frames in CUDA's memory (`memory:CUDAMemory`) when the app sink asks for it — else they copy
//! each into memory themselves (across the bus), for the renderer to upload again. Where the renderer's GPU is the
//! decoder's and exports images to CUDA (its `cuda_device_uuid`: Vulkan on an NVIDIA GPU), the sink asks for CUDA's
//! memory, and each frame is handed over as it is (`VideoBuffer::Cuda`, the buffer held): the renderer gives it images
//! of its own exported as opaque file descriptors, which are imported here into CUDA (`cuImportExternalMemory`, an
//! array of each) and the frame's planes copied into, inside the GPU (`cuMemcpy2DAsync`, waited for). No byte goes
//! through the CPU; where the renderer can't take it, the frame is read into memory by GStreamer's CUDA memory itself
//! (as the decoder did).
//!
//! The CUDA driver API (`libcuda.so.1`, NVIDIA's driver's) and GStreamer's CUDA library (`libgstcuda-1.0.so.0`,
//! gst-plugins-bad's: its decoders' memory, already loaded by them) are loaded at run time, once, only when the
//! renderer's GPU is an NVIDIA one that exports to CUDA: a machine without them (or an app that plays nothing) loads
//! neither, and an NVIDIA GPU asleep beside the one drawing isn't woken. `KOMPOZ_NO_CUDA=1` turns it off (the frames
//! then come in memory, as before). A copy that fails turns it off for the process's later sessions.

use super::*;
use kompoz_video::{CudaFrame, CudaTarget, PlaneBytes, next_cuda_id, set_cuda_target_forget, video_imports};

type CuResult = c_int;
type CuContext = Ptr;
type CuDevice = c_int;
type CuDevicePtr = u64;
type CuStream = Ptr;
type CuArray = Ptr;
type CuMipmappedArray = Ptr;
type CuExternalMemory = Ptr;

/// `GST_MAP_CUDA` (`GST_MAP_FLAG_LAST << 1`): a CUDA memory mapped as its device pointer.
const MAP_CUDA: c_uint = 1 << 17;
/// `CU_MEMORYTYPE_DEVICE`, `CU_MEMORYTYPE_ARRAY`.
const MEMORY_DEVICE: c_uint = 2;
const MEMORY_ARRAY: c_uint = 3;
/// `CU_EXTERNAL_MEMORY_HANDLE_TYPE_OPAQUE_FD`, `CUDA_EXTERNAL_MEMORY_DEDICATED`.
const HANDLE_OPAQUE_FD: c_uint = 1;
const EXTERNAL_MEMORY_DEDICATED: c_uint = 1;
/// `CU_AD_FORMAT_UNSIGNED_INT8`, `CU_AD_FORMAT_UNSIGNED_INT16`.
const FORMAT_U8: c_uint = 0x01;
const FORMAT_U16: c_uint = 0x02;

/// `CUDA_MEMCPY2D`.
#[repr(C)]
struct Memcpy2d {
    src_x_in_bytes: usize,
    src_y: usize,
    src_memory_type: c_uint,
    src_host: *const c_void,
    src_device: CuDevicePtr,
    src_array: CuArray,
    src_pitch: usize,
    dst_x_in_bytes: usize,
    dst_y: usize,
    dst_memory_type: c_uint,
    dst_host: Ptr,
    dst_device: CuDevicePtr,
    dst_array: CuArray,
    dst_pitch: usize,
    width_in_bytes: usize,
    height: usize,
}

/// `CUDA_EXTERNAL_MEMORY_HANDLE_DESC` (its handle a union of an fd, Windows' handle and name, and NvSciBuf's object:
/// 16 bytes).
#[repr(C)]
struct ExternalMemoryHandleDesc {
    r#type: c_uint,
    handle: [u64; 2],
    size: u64,
    flags: c_uint,
    reserved: [c_uint; 16],
}

/// `CUDA_ARRAY3D_DESCRIPTOR`.
#[repr(C)]
struct Array3dDescriptor {
    width: usize,
    height: usize,
    depth: usize,
    format: c_uint,
    num_channels: c_uint,
    flags: c_uint,
}

/// `CUDA_EXTERNAL_MEMORY_MIPMAPPED_ARRAY_DESC`.
#[repr(C)]
struct ExternalMemoryMipmappedArrayDesc {
    offset: u64,
    array_desc: Array3dDescriptor,
    num_levels: c_uint,
    reserved: [c_uint; 16],
}

/// The start of `GstCudaMemory`: the memory, then its `GstCudaContext` (gst-plugins-bad's CUDA library's ABI, public
/// since 1.22).
#[repr(C)]
struct CudaMemory {
    mem: Memory,
    context: Ptr,
}

macro_rules! cuda_functions {
    ($($field:ident: fn($($arg:ty),*) $(-> $ret:ty)? = $sym:literal;)*) => {
        /// The CUDA driver API's and GStreamer's CUDA library's functions used, looked up once.
        struct Cuda {
            $($field: unsafe extern "C" fn($($arg),*) $(-> $ret)?,)*
            _libraries: [Library; 2],
        }
        impl Cuda {
            fn load() -> Result<Cuda, String> {
                let cuda = Library::open(&["libcuda.so.1", "libcuda.so"])?;
                let gst_cuda = Library::open(&["libgstcuda-1.0.so.0", "libgstcuda-1.0.so"])?;
                Ok(Cuda {
                    $($field: {
                        let p = [&cuda, &gst_cuda]
                            .iter()
                            .find_map(|l| l.symbol($sym))
                            .ok_or_else(|| format!("no {}", $sym.to_string_lossy()))?;
                        // SAFETY: the field's type is the symbol's C signature as cuda.h and GStreamer's CUDA headers
                        // declare it, a function pointer as big as `p`.
                        unsafe { std::mem::transmute_copy::<*mut c_void, unsafe extern "C" fn($($arg),*) $(-> $ret)?>(&p) }
                    },)*
                    _libraries: [cuda, gst_cuda],
                })
            }
        }
    };
}

cuda_functions! {
    cu_init: fn(c_uint) -> CuResult = c"cuInit";
    cu_device_get_count: fn(*mut c_int) -> CuResult = c"cuDeviceGetCount";
    cu_device_get: fn(*mut CuDevice, c_int) -> CuResult = c"cuDeviceGet";
    cu_device_get_uuid: fn(*mut [u8; 16], CuDevice) -> CuResult = c"cuDeviceGetUuid_v2";
    cu_ctx_push_current: fn(CuContext) -> CuResult = c"cuCtxPushCurrent_v2";
    cu_ctx_pop_current: fn(*mut CuContext) -> CuResult = c"cuCtxPopCurrent_v2";
    cu_ctx_get_device: fn(*mut CuDevice) -> CuResult = c"cuCtxGetDevice";
    cu_import_external_memory: fn(*mut CuExternalMemory, *const ExternalMemoryHandleDesc) -> CuResult = c"cuImportExternalMemory";
    cu_external_memory_get_mapped_mipmapped_array: fn(*mut CuMipmappedArray, CuExternalMemory, *const ExternalMemoryMipmappedArrayDesc) -> CuResult = c"cuExternalMemoryGetMappedMipmappedArray";
    cu_mipmapped_array_get_level: fn(*mut CuArray, CuMipmappedArray, c_uint) -> CuResult = c"cuMipmappedArrayGetLevel";
    cu_mipmapped_array_destroy: fn(CuMipmappedArray) -> CuResult = c"cuMipmappedArrayDestroy";
    cu_destroy_external_memory: fn(CuExternalMemory) -> CuResult = c"cuDestroyExternalMemory";
    cu_memcpy_2d_async: fn(*const Memcpy2d, CuStream) -> CuResult = c"cuMemcpy2DAsync_v2";
    cu_stream_synchronize: fn(CuStream) -> CuResult = c"cuStreamSynchronize";
    // GStreamer's CUDA library
    gst_is_cuda_memory: fn(Ptr) -> Gboolean = c"gst_is_cuda_memory";
    gst_cuda_memory_sync: fn(Ptr) = c"gst_cuda_memory_sync";
    gst_cuda_context_get_handle: fn(Ptr) -> CuContext = c"gst_cuda_context_get_handle";
}

// SAFETY: plain function pointers (the CUDA driver API is thread-safe; a context is pushed on the calling thread for
// each use) and libraries kept open.
unsafe impl Send for Cuda {}
// SAFETY: as above: nothing in it changes after it is made.
unsafe impl Sync for Cuda {}

static CUDA: OnceLock<Option<Cuda>> = OnceLock::new();

/// CUDA, loaded and started once (none: why, logged once with `KOMPOZ_MEDIA_TRACE=1`). Only where the renderer's GPU
/// is an NVIDIA one ([`cuda_caps`]): the driver's start wakes a laptop's NVIDIA GPU.
fn cuda() -> Option<&'static Cuda> {
    CUDA.get_or_init(|| {
        let loaded = Cuda::load().and_then(|c| {
            // SAFETY: the driver API's start (flags 0), idempotent.
            let r = unsafe { (c.cu_init)(0) };
            if r == 0 { Ok(c) } else { Err(format!("cuInit failed ({r})")) }
        });
        loaded
            .map_err(|why| media_log(|| format!("no CUDA ({why}): NVIDIA's decoders give their frames in memory")))
            .ok()
    })
    .as_ref()
}

/// CUDA if [`cuda_caps`] loaded it (never loaded here: a frame or a renderer's image seen without it asked for).
fn loaded() -> Option<&'static Cuda> {
    CUDA.get().and_then(Option::as_ref)
}

/// Set when a copy failed: later sessions ask NVIDIA's decoders for frames in memory.
static FAILED: AtomicBool = AtomicBool::new(false);

/// The frames copied (`cuda_frames_copied`).
pub(super) static COPIED: AtomicU64 = AtomicU64::new(0);

/// The formats asked for in CUDA's memory (NVIDIA's decoders' that [`GPU_FORMATS`] names and a renderer takes as
/// planes of its own: 4:2:0 at 8, 10 and 12 bits, 4:4:4 and G'B'R' at 8).
const CUDA_FORMATS: &[&str] = &["NV12", "P010_10LE", "P012_LE", "Y444", "GBR"];

/// The app sink's caps for frames in CUDA's memory, where they are to be asked for: the renderer's GPU exports images
/// to CUDA and is a CUDA device here (by its UUID), CUDA and GStreamer's CUDA library load, and it isn't turned off.
pub(super) fn cuda_caps() -> Option<String> {
    if std::env::var("KOMPOZ_NO_CUDA").is_ok_and(|v| v == "1") || FAILED.load(Ordering::Relaxed) {
        return None;
    }
    let uuid = video_imports().cuda_device_uuid?;
    let c = cuda()?;
    let mut count = 0;
    // SAFETY: queries of the started driver: the devices' count, each device and its UUID written.
    let found = unsafe {
        (c.cu_device_get_count)(&mut count) == 0
            && (0..count).any(|i| {
                let mut device = 0;
                let mut id = [0u8; 16];
                (c.cu_device_get)(&mut device, i) == 0 && (c.cu_device_get_uuid)(&mut id, device) == 0 && id == uuid
            })
    };
    if !found {
        media_log(|| {
            "the renderer's GPU isn't a CUDA device here: NVIDIA's decoders give their frames in memory".into()
        });
        return None;
    }
    set_cuda_target_forget(forget);
    Some(format!("video/x-raw(memory:CUDAMemory), format=(string){{ {} }}", CUDA_FORMATS.join(", ")))
}

/// Whether `memory` (a buffer's) is CUDA's: only once [`cuda_caps`] asked for it (CUDA loaded).
///
/// # Safety
/// `memory` is a live `GstMemory`.
unsafe fn is_cuda_memory(memory: Ptr) -> Option<&'static Cuda> {
    let c = loaded()?;
    // SAFETY: the caller's memory.
    (unsafe { (c.gst_is_cuda_memory)(memory) } != 0).then_some(c)
}

/// The frame of a buffer in CUDA's memory (one memory: its planes as `planes` say, from its start), the decoder's
/// writes waited for; none if the buffer isn't one (or is one of several memories).
///
/// # Safety
/// `buffer` is a live `GstBuffer`.
pub(super) unsafe fn frame_of(
    f: &'static Functions,
    buffer: *mut Buffer,
    format: VideoPixelFormat,
    planes: &[PlaneLayout],
    (width, height): (i32, i32),
) -> Option<Box<dyn CudaFrame>> {
    // SAFETY: the caller's buffer; its first memory peeked (borrowed), read as GStreamer's CUDA memory once it says it
    // is one.
    unsafe {
        let memory = (f.gst_buffer_peek_memory)(buffer, 0);
        if memory.is_null() {
            return None;
        }
        let c = is_cuda_memory(memory)?;
        let size = (*(memory as *const Memory)).size;
        let fits = planes.len() == format.planes()
            && planes.iter().enumerate().all(|(i, p)| {
                let (w, h) = format.plane_size(i, width, height);
                let row = w as usize * format.pixel_bytes(i);
                p.stride >= row && p.offset + p.stride * (h as usize - 1) + row <= size
            });
        if !fits {
            return None;
        }
        let gst_context = (*(memory as *const CudaMemory)).context;
        if gst_context.is_null() {
            return None;
        }
        let context = (c.gst_cuda_context_get_handle)(gst_context);
        if context.is_null() {
            return None;
        }
        // (the decoder's copy into it may still be running on its stream: waited for here, on the streaming thread)
        (c.gst_cuda_memory_sync)(memory);
        let held = HeldBuffer::hold_mapped(f, buffer, None)?;
        Some(Box::new(HeldCudaFrame {
            id: next_cuda_id(),
            f,
            buffer: held,
            gst_context,
            context,
            format,
            planes: planes.to_vec(),
            size: (width, height),
        }))
    }
}

/// A frame in CUDA's memory: the decoder's buffer held (given back to its pool when the frame goes), its CUDA
/// context (alive while the buffer is: its memory holds it) and the driver's handle of it.
struct HeldCudaFrame {
    id: u64,
    f: &'static Functions,
    buffer: HeldBuffer,
    gst_context: Ptr,
    context: CuContext,
    format: VideoPixelFormat,
    planes: Vec<PlaneLayout>,
    size: (i32, i32),
}

// SAFETY: the buffer is held (GStreamer's references are atomic) and only read; the context is a handle the driver
// API takes on any thread (pushed there for each use).
unsafe impl Send for HeldCudaFrame {}
// SAFETY: as above: read only.
unsafe impl Sync for HeldCudaFrame {}

/// One image of a renderer's imported into CUDA: its external memory, the mipmapped array over it and its level 0,
/// and the context it was imported in (its `GstCudaContext` referenced: alive while the import is).
struct Import {
    gst_context: Ptr,
    context: CuContext,
    memory: CuExternalMemory,
    mipmapped: CuMipmappedArray,
    array: CuArray,
}

// SAFETY: CUDA handles, used with their context pushed on the using thread (under the imports' lock).
unsafe impl Send for Import {}

/// The renderers' images imported, by their id and the context they were imported in (a few per video size).
static IMPORTS: Mutex<Vec<(u64, Import)>> = Mutex::new(Vec::new());

/// A renderer's image gone: its imports let go of (with their contexts pushed).
fn forget(id: u64) {
    let Some(c) = loaded() else { return };
    let mut imports = IMPORTS.lock().unwrap_or_else(|e| e.into_inner());
    imports.retain(|(i, import)| {
        if *i != id {
            return true;
        }
        // SAFETY: the import's own context pushed (alive: referenced by the import), its array and memory destroyed
        // once, then the context let go of.
        unsafe {
            if (c.cu_ctx_push_current)(import.context) == 0 {
                (c.cu_mipmapped_array_destroy)(import.mipmapped);
                (c.cu_destroy_external_memory)(import.memory);
                let mut popped = std::ptr::null_mut();
                (c.cu_ctx_pop_current)(&mut popped);
            }
            if let Ok(lib) = lib() {
                (lib.f.gst_object_unref)(import.gst_context);
            }
        }
        false
    });
}

impl HeldCudaFrame {
    /// The copy, its context pushed: the targets imported (or as before), each plane copied, waited for.
    ///
    /// # Safety
    /// The frame's context is current on this thread.
    unsafe fn copy_pushed(&self, c: &Cuda, source: CuDevicePtr, targets: &[CudaTarget]) -> Result<(), String> {
        // SAFETY: as the function's: CUDA calls in the current context, on structs filled here; the targets'
        // descriptors duplicated (CUDA takes the duplicate on success).
        unsafe {
            let mut device = 0;
            let mut uuid = [0u8; 16];
            if (c.cu_ctx_get_device)(&mut device) != 0 || (c.cu_device_get_uuid)(&mut uuid, device) != 0 {
                return Err("the decoder's device unknown".into());
            }
            if targets.iter().any(|t| t.device_uuid != uuid) {
                return Err("the renderer's GPU isn't the decoder's".into());
            }
            let mut imports = IMPORTS.lock().unwrap_or_else(|e| e.into_inner());
            let mut arrays = Vec::with_capacity(targets.len());
            for t in targets {
                if let Some((_, import)) =
                    imports.iter().find(|(id, import)| *id == t.id && import.context == self.context)
                {
                    arrays.push(import.array);
                    continue;
                }
                let fd = libc_dup(t.fd);
                if fd < 0 {
                    return Err("the image's descriptor couldn't be duplicated".into());
                }
                let desc = ExternalMemoryHandleDesc {
                    r#type: HANDLE_OPAQUE_FD,
                    handle: [fd as u32 as u64, 0],
                    size: t.size,
                    flags: if t.dedicated { EXTERNAL_MEMORY_DEDICATED } else { 0 },
                    reserved: [0; 16],
                };
                let mut memory = std::ptr::null_mut();
                let r = (c.cu_import_external_memory)(&mut memory, &desc);
                if r != 0 {
                    libc_close(fd);
                    return Err(format!("cuImportExternalMemory failed ({r})"));
                }
                let array_desc = ExternalMemoryMipmappedArrayDesc {
                    offset: 0,
                    array_desc: Array3dDescriptor {
                        width: t.width as usize,
                        height: t.height as usize,
                        depth: 0,
                        format: if t.channel_bytes == 2 { FORMAT_U16 } else { FORMAT_U8 },
                        num_channels: t.channels,
                        flags: 0,
                    },
                    num_levels: 1,
                    reserved: [0; 16],
                };
                let mut mipmapped = std::ptr::null_mut();
                let mut array = std::ptr::null_mut();
                let r = (c.cu_external_memory_get_mapped_mipmapped_array)(&mut mipmapped, memory, &array_desc);
                let r = if r == 0 { (c.cu_mipmapped_array_get_level)(&mut array, mipmapped, 0) } else { r };
                if r != 0 {
                    if !mipmapped.is_null() {
                        (c.cu_mipmapped_array_destroy)(mipmapped);
                    }
                    (c.cu_destroy_external_memory)(memory);
                    return Err(format!("the image's array couldn't be mapped ({r})"));
                }
                (self.f.gst_object_ref)(self.gst_context);
                let import = Import { gst_context: self.gst_context, context: self.context, memory, mipmapped, array };
                imports.push((t.id, import));
                arrays.push(array);
            }
            drop(imports);
            let stream: CuStream = std::ptr::null_mut();
            for (i, (t, array)) in targets.iter().zip(arrays).enumerate() {
                let plane = self.planes[i];
                let copy = Memcpy2d {
                    src_x_in_bytes: 0,
                    src_y: 0,
                    src_memory_type: MEMORY_DEVICE,
                    src_host: std::ptr::null(),
                    src_device: source + plane.offset as u64,
                    src_array: std::ptr::null_mut(),
                    src_pitch: plane.stride,
                    dst_x_in_bytes: 0,
                    dst_y: 0,
                    dst_memory_type: MEMORY_ARRAY,
                    dst_host: std::ptr::null_mut(),
                    dst_device: 0,
                    dst_array: array,
                    dst_pitch: 0,
                    width_in_bytes: (t.width * t.channels * t.channel_bytes) as usize,
                    height: t.height as usize,
                };
                let r = (c.cu_memcpy_2d_async)(&copy, stream);
                if r != 0 {
                    return Err(format!("cuMemcpy2DAsync failed ({r})"));
                }
            }
            let r = (c.cu_stream_synchronize)(stream);
            if r != 0 {
                return Err(format!("cuStreamSynchronize failed ({r})"));
            }
            Ok(())
        }
    }
}

impl CudaFrame for HeldCudaFrame {
    fn id(&self) -> u64 {
        self.id
    }

    fn copy_into(&self, targets: &[CudaTarget]) -> bool {
        let Some(c) = loaded() else { return false };
        let fits = targets.len() == self.planes.len()
            && targets.iter().enumerate().all(|(i, t)| {
                let (w, h) = self.format.plane_size(i, self.size.0, self.size.1);
                (t.width, t.height) == (w as u32, h as u32)
                    && (t.channels * t.channel_bytes) as usize == self.format.pixel_bytes(i)
            });
        if !fits {
            return false;
        }
        // SAFETY: the held buffer mapped as CUDA's device pointer (read; unmapped when dropped); its context pushed
        // around the copy and popped.
        let result = unsafe {
            let Some(mapped) = HeldBuffer::hold_mapped(self.f, self.buffer.buffer, Some(MAP_READ | MAP_CUDA)) else {
                return false;
            };
            if (c.cu_ctx_push_current)(self.context) != 0 {
                return false;
            }
            let result = self.copy_pushed(c, mapped.mapped_at(), targets);
            let mut popped = std::ptr::null_mut();
            (c.cu_ctx_pop_current)(&mut popped);
            result
        };
        match result {
            Ok(()) => {
                COPIED.fetch_add(1, Ordering::Relaxed);
                static TOLD: AtomicBool = AtomicBool::new(false);
                if !TOLD.swap(true, Ordering::Relaxed) {
                    media_log(|| "NVIDIA's frames copied by CUDA into the renderer's images (inside the GPU)".into());
                }
                true
            }
            Err(why) => {
                FAILED.store(true, Ordering::Relaxed);
                kompoz_platform_sys::system::log(&format!(
                    "kompoz: media: a CUDA frame couldn't be copied into the renderer's images ({why}): read back \
                     instead, and later players' frames come in memory"
                ));
                false
            }
        }
    }

    fn download(&self) -> Option<(PlaneBytes, Vec<PlaneLayout>)> {
        // SAFETY: the held buffer mapped for reading (GStreamer's CUDA memory copies it into memory of its own).
        let held = unsafe { HeldBuffer::hold_mapped(self.f, self.buffer.buffer, Some(MAP_READ)) }?;
        Some((Box::new(held), self.planes.clone()))
    }
}

unsafe extern "C" {
    #[link_name = "dup"]
    fn libc_dup_raw(fd: c_int) -> c_int;
    #[link_name = "close"]
    fn libc_close_raw(fd: c_int) -> c_int;
}

fn libc_dup(fd: i32) -> i32 {
    // SAFETY: dup of a descriptor the renderer holds open while its image lives (it calls in with it).
    unsafe { libc_dup_raw(fd) }
}

fn libc_close(fd: i32) {
    // SAFETY: a descriptor dup'd here that nothing took.
    unsafe { libc_close_raw(fd) };
}
