//! (stage 19) The Direct3D 11 backend (Windows'): a device on a hardware adapter of feature level 11_0 or later, else
//! on WARP (Windows' own renderer on the CPU), drawing what the Vulkan one draws — the same shaders (their HLSL,
//! compiled at run time: [`shader`]), the same frames.
//!
//! - Adapters: `KOMPOZ_GPU_DEVICE=<part of a name>` picks one; else the app's [`GpuPriority`](crate::device::GpuPriority)
//!   (Auto: DXGI's first, the one the main screen is on; Integrated / Discrete: DXGI's by power preference). Software
//!   adapters (the Basic Render Driver), hardware below feature level 11_0 (10_x: not supported; WARP draws there
//!   instead) and [`blocked`](crate::device::blocked) drivers are passed over. [`software`](crate::device::software)
//!   (`KOMPOZ_GPU_SOFTWARE=1`, the app's `GpuBackend::Software`) goes to WARP at once.
//! - `KOMPOZ_GPU_VALIDATION=1`: the debug layer (d3d11sdklayers.dll: Windows' optional "Graphics Tools"; logged and
//!   gone on without where it isn't installed), its errors logged and counted.
//! - Frames: [`frame`]; passes: [`pass`]; textures: [`texture`]; the window's swapchain (flip model, HDR10 / scRGB)
//!   and a [`FrameSink`]'s targets: [`swapchain`]; video frames and other APIs' targets (shared NT handles):
//!   [`video`].
//! - A device removed (a driver's reset — TDR —, update or crash, the GPU unplugged) is found as calls fail:
//!   [`Device::device_lost`] says so, the reason logged, and the app makes a device again (all of its resources).

// (A graphics API's calls: unsafe, each block saying why it is sound.)
#![allow(unsafe_code)]

mod frame;
mod pass;
mod pipeline;
mod shader;
mod swapchain;
mod texture;
mod video;

use self::frame::{Chunk, FRAMES_IN_FLIGHT, Frame};
use self::pipeline::{DxPipeline, Maker};
use self::shader::ShaderCache;
use self::swapchain::{SinkTargets, Swapchain};
use self::texture::Textures;
use crate::device::{
    Backend, BufferRef, ClearColor, Device, ExternalTarget, Format, FrameSink, GpuFrameTime, GpuPriority, HdrEncoding,
    HdrEncodings, IRect, MAX_TEXTURES, Pipeline, PipelineDesc, PipelineFactory, PipelineId, Retired, RetiredQueue,
    Sampler, Surface, Texture, TextureId, TextureUsage, blocked, env_is_one, gpu_priority, log, software,
};
use kompoz_graphics::colorimetry::HdrMetadata;
use kompoz_graphics::external::ExternalImage;
use std::collections::HashMap;
use std::sync::Arc;
use std::sync::atomic::Ordering;
use windows::Win32::Foundation::HMODULE;
use windows::Win32::Graphics::Direct3D::{
    D3D_DRIVER_TYPE_UNKNOWN, D3D_DRIVER_TYPE_WARP, D3D_FEATURE_LEVEL, D3D_FEATURE_LEVEL_11_0, D3D_FEATURE_LEVEL_11_1,
};
use windows::Win32::Graphics::Direct3D11::{
    D3D11_BIND_CONSTANT_BUFFER, D3D11_BUFFER_DESC, D3D11_CPU_ACCESS_WRITE, D3D11_CREATE_DEVICE_BGRA_SUPPORT,
    D3D11_CREATE_DEVICE_DEBUG, D3D11_CREATE_DEVICE_FLAG, D3D11_CULL_NONE, D3D11_FILL_SOLID,
    D3D11_MESSAGE_SEVERITY_CORRUPTION, D3D11_MESSAGE_SEVERITY_ERROR, D3D11_RASTERIZER_DESC, D3D11_SDK_VERSION,
    D3D11_USAGE_DYNAMIC, D3D11CreateDevice, ID3D11Buffer, ID3D11Device, ID3D11DeviceContext, ID3D11InfoQueue,
    ID3D11Query, ID3D11RasterizerState, ID3D11SamplerState,
};
use windows::Win32::Graphics::Dxgi::{
    CreateDXGIFactory1, DXGI_ADAPTER_DESC1, DXGI_ADAPTER_FLAG_SOFTWARE, DXGI_ERROR_DEVICE_HUNG,
    DXGI_ERROR_DEVICE_REMOVED, DXGI_ERROR_DEVICE_RESET, DXGI_GPU_PREFERENCE_HIGH_PERFORMANCE,
    DXGI_GPU_PREFERENCE_MINIMUM_POWER, IDXGIAdapter1, IDXGIDevice, IDXGIDevice1, IDXGIFactory1, IDXGIFactory6,
};
use windows::core::{HRESULT, Interface};

/// What presenting with Direct3D 11 needs from the window system: the window (an `HWND`) its swapchain is made for,
/// and what shows its frames instead while it says so.
pub struct D3D11Surface {
    pub hwnd: isize,
    pub frame_sink: Option<Box<dyn FrameSink>>,
}

/// The device, shared with the threads pipelines are made on (Direct3D 11's device is free-threaded; its immediate
/// context, which isn't, stays on the device's thread).
#[derive(Clone)]
pub(crate) struct SharedDevice(pub ID3D11Device);

// SAFETY: ID3D11Device's methods are free-threaded (Direct3D 11 is thread-safe unless made with
// D3D11_CREATE_DEVICE_SINGLETHREADED, which it isn't).
unsafe impl Send for SharedDevice {}
// SAFETY: as above.
unsafe impl Sync for SharedDevice {}

/// The uniforms' constant buffer's size (the most a draw has: [`crate::device::MAX_UNIFORMS`]).
const UNIFORM_BYTES: u32 = 128;

/// An adapter found: what it is, and whether the app may draw on it.
#[derive(Clone, Debug)]
pub(crate) struct AdapterInfo {
    pub name: String,
    pub vendor: u32,
    pub device: u32,
    pub luid: [u8; 8],
    pub software: bool,
}

fn adapter_info(adapter: &IDXGIAdapter1) -> Option<AdapterInfo> {
    // SAFETY: a query of the adapter.
    let d: DXGI_ADAPTER_DESC1 = unsafe { adapter.GetDesc1() }.ok()?;
    let len = d.Description.iter().position(|&c| c == 0).unwrap_or(d.Description.len());
    let mut luid = [0u8; 8];
    luid[..4].copy_from_slice(&d.AdapterLuid.LowPart.to_le_bytes());
    luid[4..].copy_from_slice(&d.AdapterLuid.HighPart.to_le_bytes());
    Some(AdapterInfo {
        name: String::from_utf16_lossy(&d.Description[..len]),
        vendor: d.VendorId,
        device: d.DeviceId,
        luid,
        // (Microsoft's Basic Render Driver, 0x1414:0x8c, is WARP behind an adapter not flagged software: a VM's, CI's.)
        software: d.Flags & DXGI_ADAPTER_FLAG_SOFTWARE.0 as u32 != 0 || (d.VendorId == 0x1414 && d.DeviceId == 0x8c),
    })
}

/// The system's adapters in the order the app's GPU priority asks for (DXGI's: the main screen's first; by power
/// preference for Integrated and Discrete, where DXGI 1.6 has it).
fn adapters() -> Vec<(IDXGIAdapter1, AdapterInfo)> {
    // SAFETY: DXGI's factory, made and queried on this thread.
    unsafe {
        let Ok(factory) = CreateDXGIFactory1::<IDXGIFactory1>() else { return Vec::new() };
        let preference = match gpu_priority() {
            GpuPriority::Auto => None,
            GpuPriority::Integrated => Some(DXGI_GPU_PREFERENCE_MINIMUM_POWER),
            GpuPriority::Discrete => Some(DXGI_GPU_PREFERENCE_HIGH_PERFORMANCE),
        };
        let factory6 = factory.cast::<IDXGIFactory6>().ok();
        let mut found = Vec::new();
        for i in 0.. {
            let adapter = match (&factory6, preference) {
                (Some(f6), Some(p)) => f6.EnumAdapterByGpuPreference::<IDXGIAdapter1>(i, p),
                _ => factory.EnumAdapters1(i),
            };
            let Ok(adapter) = adapter else { break };
            if let Some(info) = adapter_info(&adapter) {
                found.push((adapter, info));
            }
        }
        found
    }
}

/// Whether the system has a hardware adapter Direct3D 11 draws on (feature level 11_0 or later, not blocked): the
/// backends' automatic order's question.
pub fn has_hardware_device() -> bool {
    adapters().iter().any(|(adapter, info)| usable(info) && make_device(Some(adapter), false).is_ok())
}

/// Whether an adapter may be drawn on (hardware, not blocked, the one `KOMPOZ_GPU_DEVICE` names if it names one).
fn usable(info: &AdapterInfo) -> bool {
    if info.software {
        return false;
    }
    if let Some(why) = blocked(Backend::D3D11, info.vendor, info.device, &info.name) {
        log(&format!("kompoz: Direct3D 11: {} passed over: {why}", info.name));
        return false;
    }
    match std::env::var("KOMPOZ_GPU_DEVICE") {
        Ok(part) if !part.trim().is_empty() => info.name.to_lowercase().contains(&part.trim().to_lowercase()),
        _ => true,
    }
}

/// A device on `adapter` (none: WARP), at feature level 11_0 or later; with the debug layer if `debug`.
fn make_device(
    adapter: Option<&IDXGIAdapter1>,
    debug: bool,
) -> windows::core::Result<(ID3D11Device, ID3D11DeviceContext, D3D_FEATURE_LEVEL)> {
    let levels = [D3D_FEATURE_LEVEL_11_1, D3D_FEATURE_LEVEL_11_0];
    let mut flags = D3D11_CREATE_DEVICE_BGRA_SUPPORT;
    if debug {
        flags |= D3D11_CREATE_DEVICE_DEBUG;
    }
    let driver = if adapter.is_some() { D3D_DRIVER_TYPE_UNKNOWN } else { D3D_DRIVER_TYPE_WARP };
    let adapter: Option<windows::Win32::Graphics::Dxgi::IDXGIAdapter> = adapter.and_then(|a| a.cast().ok());
    let adapter = adapter.as_ref();
    let (mut device, mut context, mut level) = (None, None, D3D_FEATURE_LEVEL::default());
    let try_levels = |levels: &[D3D_FEATURE_LEVEL],
                      device: &mut Option<ID3D11Device>,
                      context: &mut Option<ID3D11DeviceContext>,
                      level: &mut D3D_FEATURE_LEVEL,
                      flags: D3D11_CREATE_DEVICE_FLAG| {
        // SAFETY: an adapter of DXGI's (or none, with WARP's driver type), the levels asked for, the objects written
        // ours.
        unsafe {
            D3D11CreateDevice(
                adapter,
                driver,
                HMODULE::default(),
                flags,
                Some(levels),
                D3D11_SDK_VERSION,
                Some(device),
                Some(level),
                Some(context),
            )
        }
    };
    // (A runtime without 11_1 — Windows 7's without its platform update — refuses the list that has it.)
    if try_levels(&levels, &mut device, &mut context, &mut level, flags).is_err() {
        try_levels(&levels[1..], &mut device, &mut context, &mut level, flags)?;
    }
    match (device, context) {
        (Some(d), Some(c)) => Ok((d, c, level)),
        _ => Err(windows::core::Error::from_hresult(HRESULT(0x80004005u32 as i32))),
    }
}

/// The device made the frames are recorded on: its objects, its tables, what each frame has.
pub struct D3D11Device {
    device: ID3D11Device,
    context: ID3D11DeviceContext,
    info_queue: Option<ID3D11InfoQueue>,
    adapter: AdapterInfo,
    warp: bool,
    level: D3D_FEATURE_LEVEL,
    max_dimension: i32,
    maker: Arc<Maker>,
    retired: Arc<RetiredQueue>,
    textures: Textures,
    frames: [Frame; FRAMES_IN_FLIGHT],
    frame_index: usize,
    chunks: Vec<Chunk>,
    uniforms: ID3D11Buffer,
    rasterizer: ID3D11RasterizerState,
    samplers: Vec<(Sampler, ID3D11SamplerState)>,
    clear: Option<DxPipeline>,
    // A pass's state.
    target: Option<TextureId>,
    pass_area: IRect,
    scissor_empty: bool,
    pipeline: Option<Arc<DxPipeline>>,
    bound: [(Option<TextureId>, Sampler); MAX_TEXTURES],
    in_frame: bool,
    // The window's.
    swapchain: Option<Swapchain>,
    drawable_size: Option<Box<dyn Fn() -> (i32, i32) + Send>>,
    sink: Option<Box<dyn FrameSink>>,
    sink_targets: SinkTargets,
    // Other APIs' textures: video frames (by their decoders' buffers) and targets.
    imports: HashMap<u64, video::Imported>,
    frame_count: u64,
    targets: Vec<TextureId>,
    // Timing.
    timing: bool,
    timestamp_pool: Vec<ID3D11Query>,
    event_pool: Vec<ID3D11Query>,
    timing_open: Option<(String, ID3D11Query, ID3D11Query)>,
    timed: Vec<GpuFrameTime>,
    /// The device was removed: why.
    lost: Option<String>,
    errors: u32,
}

impl D3D11Device {
    pub fn new(surface: Surface) -> Result<D3D11Device, String> {
        if !shader::has_compiler() {
            return Err("Direct3D 11: no shader compiler (d3dcompiler_47.dll)".into());
        }
        let debug = env_is_one("KOMPOZ_GPU_VALIDATION");
        let make = |adapter: Option<&IDXGIAdapter1>| match make_device(adapter, debug) {
            Ok(made) => Some(made),
            Err(e) if debug => {
                log(&format!(
                    "kompoz: Direct3D 11: no debug layer ({e}: Windows' optional \"Graphics Tools\"): without it"
                ));
                make_device(adapter, false).ok()
            }
            Err(_) => None,
        };
        let mut made = None;
        if !software() {
            for (adapter, info) in adapters() {
                if !usable(&info) {
                    continue;
                }
                match make(Some(&adapter)) {
                    Some(m) => {
                        made = Some((m, info, false));
                        break;
                    }
                    None => log(&format!("kompoz: Direct3D 11: {}: no feature level 11_0 (passed over)", info.name)),
                }
            }
        }
        if made.is_none()
            && let Some(m) = make(None)
        {
            // (WARP's adapter: the device's own.)
            let info = warp_adapter(&m.0).unwrap_or(AdapterInfo {
                name: "Microsoft Basic Render Driver".into(),
                vendor: 0x1414,
                device: 0x8c,
                luid: [0; 8],
                software: true,
            });
            made = Some((m, info, true));
        }
        let Some(((device, context, level), adapter, warp)) = made else {
            return Err("Direct3D 11: no device (no adapter of feature level 11_0, nor WARP)".into());
        };
        let info_queue = device.cast::<ID3D11InfoQueue>().ok();
        if let Ok(dxgi) = device.cast::<IDXGIDevice1>() {
            // SAFETY: a setting of the device's (the frames the CPU may be ahead: the device's own frames in flight).
            let _ = unsafe { dxgi.SetMaximumFrameLatency(FRAMES_IN_FLIGHT as u32) };
        }
        let mut uniforms = None;
        let desc = D3D11_BUFFER_DESC {
            ByteWidth: UNIFORM_BYTES,
            Usage: D3D11_USAGE_DYNAMIC,
            BindFlags: D3D11_BIND_CONSTANT_BUFFER.0 as u32,
            CPUAccessFlags: D3D11_CPU_ACCESS_WRITE.0 as u32,
            MiscFlags: 0,
            StructureByteStride: 0,
        };
        let mut rasterizer = None;
        let raster = D3D11_RASTERIZER_DESC {
            FillMode: D3D11_FILL_SOLID,
            CullMode: D3D11_CULL_NONE,
            FrontCounterClockwise: false.into(),
            DepthBias: 0,
            DepthBiasClamp: 0.0,
            SlopeScaledDepthBias: 0.0,
            DepthClipEnable: false.into(),
            ScissorEnable: true.into(),
            MultisampleEnable: false.into(),
            AntialiasedLineEnable: false.into(),
        };
        // SAFETY: valid descriptions; the objects written ours.
        unsafe {
            device.CreateBuffer(&desc, None, Some(&mut uniforms)).map_err(|e| format!("Direct3D 11: {e}"))?;
            device.CreateRasterizerState(&raster, Some(&mut rasterizer)).map_err(|e| format!("Direct3D 11: {e}"))?;
        }
        let retired = Arc::new(RetiredQueue::default());
        let shaders = ShaderCache::open(surface.pipeline_cache.clone());
        let maker = Arc::new(Maker::new(SharedDevice(device.clone()), shaders, retired.clone()));
        let (window, sink) = match surface.d3d11 {
            Some(s) => (Some(s.hwnd), s.frame_sink),
            None => (None, None),
        };
        let mut made = D3D11Device {
            device,
            context,
            info_queue,
            adapter,
            warp,
            level,
            max_dimension: 16384,
            maker,
            retired,
            textures: Textures::default(),
            frames: Default::default(),
            frame_index: 0,
            chunks: Vec::new(),
            uniforms: uniforms.ok_or("Direct3D 11: no constant buffer")?,
            rasterizer: rasterizer.ok_or("Direct3D 11: no rasterizer state")?,
            samplers: Vec::new(),
            clear: None,
            target: None,
            pass_area: IRect::new(0, 0, 0, 0),
            scissor_empty: false,
            pipeline: None,
            bound: [(None, Sampler::default()); MAX_TEXTURES],
            in_frame: false,
            swapchain: None,
            drawable_size: surface.drawable_size,
            sink,
            sink_targets: SinkTargets::default(),
            imports: HashMap::new(),
            frame_count: 0,
            targets: Vec::new(),
            timing: false,
            timestamp_pool: Vec::new(),
            event_pool: Vec::new(),
            timing_open: None,
            timed: Vec::new(),
            lost: None,
            errors: 0,
        };
        // (A sink that takes every frame — a transparent window shown through DirectComposition — leaves the window
        // without a swapchain of the device's.)
        if let Some(hwnd) = window
            && !made.sink.as_mut().is_some_and(|s| s.only())
        {
            made.swapchain = Some(made.make_swapchain(hwnd)?);
        }
        Ok(made)
    }

    /// Whether `hr` says the device was removed: noted (the reason logged once) if so.
    pub(super) fn check_removed(&mut self, hr: HRESULT) -> bool {
        if ![DXGI_ERROR_DEVICE_REMOVED, DXGI_ERROR_DEVICE_RESET, DXGI_ERROR_DEVICE_HUNG].contains(&hr) {
            return false;
        }
        if self.lost.is_none() {
            // SAFETY: a query of the device.
            let reason = unsafe { self.device.GetDeviceRemovedReason() };
            let why = match reason {
                Err(e) => format!("{e} ({:#x})", e.code().0 as u32),
                Ok(()) => format!("{:#x}", hr.0 as u32),
            };
            log(&format!("kompoz: Direct3D 11: the device was removed ({why}): made again"));
            self.lost = Some(why);
        }
        true
    }

    /// The pipeline for an id (none: gone).
    fn pipeline(&self, id: PipelineId) -> Option<Arc<DxPipeline>> {
        self.maker.get(id)
    }

    /// What was let go of since the last frame: out of the tables (Direct3D releases each object once the GPU is
    /// done with it).
    fn release_retired(&mut self) {
        for retired in self.retired.take() {
            match retired {
                Retired::Texture(id) => {
                    self.textures.remove(id);
                }
                Retired::Pipeline(id) => self.maker.remove(id),
            }
        }
    }

    /// The debug layer's messages since the last call: logged, its errors counted.
    fn drain_messages(&mut self) {
        let Some(queue) = &self.info_queue else { return };
        // SAFETY: queries of the debug layer's queue; each message read into memory of the size it says.
        unsafe {
            let n = queue.GetNumStoredMessages();
            for i in 0..n {
                let mut len = 0usize;
                if queue.GetMessage(i, None, &mut len).is_err() || len == 0 {
                    continue;
                }
                let mut buffer = vec![0u64; len.div_ceil(8)];
                let message = buffer.as_mut_ptr().cast::<windows::Win32::Graphics::Direct3D11::D3D11_MESSAGE>();
                if queue.GetMessage(i, Some(message), &mut len).is_err() {
                    continue;
                }
                let m = &*message;
                let text = std::slice::from_raw_parts(m.pDescription, m.DescriptionByteLength.saturating_sub(1));
                let error =
                    m.Severity == D3D11_MESSAGE_SEVERITY_ERROR || m.Severity == D3D11_MESSAGE_SEVERITY_CORRUPTION;
                if error {
                    self.errors += 1;
                }
                log(&format!(
                    "kompoz: Direct3D 11 {}: {}",
                    if error { "error" } else { "message" },
                    String::from_utf8_lossy(text)
                ));
            }
            queue.ClearStoredMessages();
        }
    }
}

/// WARP's adapter (its device's, through DXGI).
fn warp_adapter(device: &ID3D11Device) -> Option<AdapterInfo> {
    let dxgi = device.cast::<IDXGIDevice>().ok()?;
    // SAFETY: queries of the device's adapter.
    let adapter: IDXGIAdapter1 = unsafe { dxgi.GetAdapter() }.ok()?.cast().ok()?;
    adapter_info(&adapter)
}

impl Device for D3D11Device {
    fn backend(&self) -> Backend {
        Backend::D3D11
    }

    fn device_name(&self) -> String {
        let level = if self.level == D3D_FEATURE_LEVEL_11_1 { "11_1" } else { "11_0" };
        if self.warp {
            format!("WARP (Windows' own, on the CPU), feature level {level}")
        } else {
            format!("{}, feature level {level}", self.adapter.name)
        }
    }

    fn validation_errors(&self) -> u32 {
        self.errors + self.maker.failed.load(Ordering::Relaxed) as u32
    }

    fn device_lost(&self) -> bool {
        self.lost.is_some()
    }

    fn clip_y_down(&self) -> bool {
        false
    }

    fn create_texture(&mut self, width: i32, height: i32, format: Format, usage: TextureUsage) -> Option<Texture> {
        let id = self.make_texture(width, height, format, usage)?;
        Some(Texture::new(id, self.retired.clone()))
    }

    fn max_texture_dimension(&self) -> i32 {
        self.max_dimension
    }

    fn create_pipeline(&mut self, desc: &PipelineDesc<'_>) -> Option<Pipeline> {
        self.maker.make(desc)
    }

    fn pipeline_factory(&self) -> Option<Arc<dyn PipelineFactory>> {
        Some(self.maker.clone())
    }

    fn swapchain_format(&self) -> Format {
        self.swapchain.as_ref().map_or(Format::Bgra8, |s| s.format())
    }

    fn begin_frame(&mut self) {
        self.release_retired();
        self.drain_messages();
        self.frame_count += 1;
        self.start_frame();
        self.age_imports();
    }

    fn swapchain_texture(&mut self) -> Option<TextureId> {
        if self.lost.is_some() {
            return None;
        }
        if self.sinking() {
            return self.acquire_sink();
        }
        self.acquire_backbuffer()
    }

    fn surface_changed(&mut self) {
        if let Some(s) = self.swapchain.as_mut() {
            s.size = (0, 0);
        }
    }

    fn write_frame_data(&mut self, data: &[u8], alignment: usize) -> Option<BufferRef> {
        self.write_data(data, alignment)
    }

    fn upload(&mut self, texture: TextureId, region: IRect, pixels: &[u8], row_bytes: usize) {
        self.upload_texels(texture, region, pixels, row_bytes);
    }

    fn begin_pass(&mut self, target: TextureId, clear: Option<ClearColor>, reads: &[TextureId], area: Option<IRect>) {
        let _ = reads; // (Direct3D 11 orders a texture's reads after its writes itself.)
        self.start_pass(target, clear, area);
    }

    fn set_pipeline(&mut self, pipeline: PipelineId) {
        self.bind_pipeline(pipeline);
    }

    fn set_scissor(&mut self, rect: IRect) {
        self.set_pass_scissor(rect);
    }

    fn set_uniforms(&mut self, data: &[u8]) {
        self.push_uniforms(data);
    }

    fn set_texture(&mut self, slot: usize, texture: TextureId, sampler: Sampler) {
        self.bind_texture(slot, texture, sampler);
    }

    fn draw(&mut self, instances: Option<BufferRef>, vertex_count: u32, instance_count: u32) {
        self.draw_instances(instances, vertex_count, instance_count);
    }

    fn end_pass(&mut self) {
        self.finish_pass();
    }

    fn generate_mipmaps(&mut self, texture: TextureId) {
        self.make_mipmaps(texture);
    }

    fn discard(&mut self, texture: TextureId) {
        if let Some(t) = self.textures.get_mut(texture) {
            t.discarded = true;
        }
    }

    fn import_external(&mut self, frame: &ExternalImage<'_>) -> Option<Vec<TextureId>> {
        self.import_frame(frame)
    }

    fn supports_format(&self, format: Format) -> bool {
        // SAFETY: a query of the device.
        let support = unsafe { self.device.CheckFormatSupport(texture::dx_format(format)) }.unwrap_or(0);
        support & windows::Win32::Graphics::Direct3D11::D3D11_FORMAT_SUPPORT_TEXTURE2D.0 as u32 != 0
    }

    fn hdr_encodings(&self) -> HdrEncodings {
        self.output_hdr_encodings()
    }

    fn set_hdr_output(&mut self, encoding: Option<HdrEncoding>, metadata: Option<HdrMetadata>) -> bool {
        self.want_hdr(encoding, metadata)
    }

    fn hdr_output(&self) -> Option<HdrEncoding> {
        if self.sink_targets.acquired || self.sink_targets.showing {
            return None; // (A sink's frames are 8-bit.)
        }
        self.swapchain.as_ref().and_then(|s| s.hdr)
    }

    fn d3d11_adapter_luid(&self) -> Option<[u8; 8]> {
        Some(self.adapter.luid)
    }

    fn keep_until_done(&mut self, object: Box<dyn std::any::Any>) {
        self.frames[self.frame_index].kept.push(object);
    }

    fn copy_texture(&mut self, source: TextureId, region: IRect, destination: TextureId, x: i32, y: i32) {
        self.copy_texels(source, region, destination, x, y);
    }

    fn read_pixels(&mut self, texture: TextureId, region: IRect) -> Vec<u8> {
        self.read_texels(texture, region)
    }

    fn end_frame(&mut self, present: bool) {
        if self.target.is_some() {
            self.finish_pass();
        }
        self.end_frame_queries();
        self.in_frame = false;
        if self.sink_targets.acquired {
            self.end_sink_frame(present);
        } else if present {
            self.present();
        }
        self.maker.shaders.keep();
        self.drain_messages();
    }

    fn set_gpu_timing(&mut self, on: bool) -> bool {
        self.timing = on;
        on
    }

    fn take_gpu_times(&mut self) -> Vec<GpuFrameTime> {
        std::mem::take(&mut self.timed)
    }

    fn import_target(&mut self, target: ExternalTarget, width: i32, height: i32, format: Format) -> Option<TextureId> {
        match target {
            ExternalTarget::D3D11(handle) => self.open_target(handle, width, height, format),
            ExternalTarget::HardwareBuffer(_) => None,
        }
    }

    fn forget_target(&mut self, texture: TextureId) {
        self.targets.retain(|t| *t != texture);
        self.textures.remove(texture);
    }

    fn release_target(&mut self, texture: TextureId) {
        let _ = texture;
        // (Shared without a keyed mutex: the other device reads it after this one's work is submitted.)
        // SAFETY: submits what was recorded.
        unsafe { self.context.Flush() };
    }

    fn wait_idle(&mut self) {
        self.wait_for_gpu();
    }
}

impl Drop for D3D11Device {
    fn drop(&mut self) {
        self.wait_for_gpu();
        // (The frames' kept objects — video frames — let go of once the GPU is done with them.)
        for frame in &mut self.frames {
            frame.kept.clear();
        }
        self.maker.shaders.keep();
        self.maker.clear();
        self.textures.clear();
        self.swapchain = None;
        // SAFETY: what the context still binds let go of.
        unsafe {
            self.context.ClearState();
            self.context.Flush();
        }
    }
}
