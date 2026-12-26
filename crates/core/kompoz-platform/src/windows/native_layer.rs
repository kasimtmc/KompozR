//! (stage 17 V7) Native layers on Windows ([`NativeLayer`]: a video's, media3's SurfaceView way), under the window's
//! content as on Wayland and the web: while a window has one, it shows through DirectComposition — a topmost target
//! on its window whose root holds the layers' visuals (a player's swapchain the content of each, at its place,
//! clipped to the part that shows) under the UI's visual, a composition swapchain with premultiplied alpha the
//! renderer's frames go to (a [`FrameSink`]: Direct3D 11 textures it shares on the same adapter, copied into the
//! swapchain; its frames read back and uploaded where the adapters differ). The composable leaves a transparent hole
//! over its layer, so what the app draws over the picture — translucent controls, anti-aliased subtitles, shadows —
//! blends with it. The window's own Vulkan swapchain takes the frames again once no layer is left (the target's
//! root taken away as it has presented). Normal windows never go through it (their latency unchanged).
//!
//! (stage 20) A transparent window is shown through it whole, from its start ([`CompositionSlot::make_whole`]): the
//! window made without a redirection surface (WS_EX_NOREDIRECTIONBITMAP), every frame in the premultiplied composition
//! swapchain (the device makes no swapchain of its own: [`FrameSink::only`]), what it doesn't draw showing what is
//! behind it — no frame read back where the renderer's adapter shares its textures (a layered window's pixels were
//! read back at every changed frame) —, its native layers under the UI's visual as a normal window's. Where
//! DirectComposition can't be had (wine) it is a layered window as before (`window`).

#![allow(unsafe_code)]

use ::windows::Win32::Foundation::{CloseHandle, HANDLE, HMODULE, HWND};
use ::windows::Win32::Graphics::Direct2D::Common::D2D_RECT_F;
use ::windows::Win32::Graphics::Direct3D::{
    D3D_DRIVER_TYPE, D3D_DRIVER_TYPE_HARDWARE, D3D_DRIVER_TYPE_UNKNOWN, D3D_DRIVER_TYPE_WARP, D3D_FEATURE_LEVEL_10_0,
    D3D_FEATURE_LEVEL_11_0,
};
use ::windows::Win32::Graphics::Direct3D11::{
    D3D11_BIND_RENDER_TARGET, D3D11_BIND_SHADER_RESOURCE, D3D11_CREATE_DEVICE_BGRA_SUPPORT, D3D11_QUERY_DESC,
    D3D11_QUERY_EVENT, D3D11_RESOURCE_MISC_SHARED, D3D11_RESOURCE_MISC_SHARED_NTHANDLE, D3D11_SDK_VERSION,
    D3D11_TEXTURE2D_DESC, D3D11_USAGE_DEFAULT, D3D11CreateDevice, ID3D11Device, ID3D11DeviceContext, ID3D11Query,
    ID3D11Texture2D,
};
use ::windows::Win32::Graphics::DirectComposition::{
    DCompositionCreateDevice2, IDCompositionDesktopDevice, IDCompositionTarget, IDCompositionVisual,
    IDCompositionVisual2,
};
use ::windows::Win32::Graphics::Dxgi::Common::{
    DXGI_ALPHA_MODE_PREMULTIPLIED, DXGI_FORMAT, DXGI_FORMAT_B8G8R8A8_UNORM, DXGI_FORMAT_R8G8B8A8_UNORM,
    DXGI_SAMPLE_DESC,
};
use ::windows::Win32::Graphics::Dxgi::{
    CreateDXGIFactory1, DXGI_PRESENT, DXGI_SCALING_STRETCH, DXGI_SHARED_RESOURCE_READ, DXGI_SHARED_RESOURCE_WRITE,
    DXGI_SWAP_CHAIN_DESC1, DXGI_SWAP_CHAIN_FLAG, DXGI_SWAP_EFFECT_FLIP_SEQUENTIAL, DXGI_USAGE_RENDER_TARGET_OUTPUT,
    IDXGIAdapter1, IDXGIDevice, IDXGIFactory1, IDXGIFactory2, IDXGIResource1, IDXGISwapChain1,
};
use ::windows_core::{HRESULT, IUnknown, Interface};
use kompoz_gpu::device::FrameSink;
use kompoz_graphics::IntRect;
use kompoz_ui::platform::{NativeLayer, NativeLayerHandle};
use std::cell::Cell;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

/// A window's DirectComposition tree while it has native layers: the device, the topmost target on the window, its
/// root (shown once the UI's visual holds a frame) and the UI's visual over the layers'. DirectComposition's objects
/// are free-threaded: the window's thread places the layers, the render thread presents the UI's frames, a player's
/// thread sets its swapchain as its layer's content.
pub(super) struct Composition {
    device: IDCompositionDesktopDevice,
    target: IDCompositionTarget,
    root: IDCompositionVisual2,
    ui: IDCompositionVisual2,
    /// The layers alive.
    layers: AtomicUsize,
    /// (stage 20) The whole window is shown through it (a transparent window): every frame goes to the UI's visual.
    whole: bool,
    /// The root is the target's.
    shown: AtomicBool,
}

// SAFETY: DirectComposition's objects are free-threaded (their calls synchronized by the device).
unsafe impl Send for Composition {}
// SAFETY: as above.
unsafe impl Sync for Composition {}

impl Composition {
    /// The tree for `hwnd` (its target made; nothing shown yet); `whole`: the window shown through it whole.
    fn new(hwnd: HWND, whole: bool) -> Option<Composition> {
        // SAFETY: a device of our own (no rendering device: its content are swapchains), a target on our window.
        unsafe {
            let device: IDCompositionDesktopDevice = DCompositionCreateDevice2(None).ok()?;
            let target = device.CreateTargetForHwnd(hwnd, true).ok()?;
            let root = device.CreateVisual().ok()?;
            let ui = device.CreateVisual().ok()?;
            root.AddVisual(&ui, true, None).ok()?;
            let layers = AtomicUsize::new(0);
            Some(Composition { device, target, root, ui, layers, whole, shown: AtomicBool::new(false) })
        }
    }

    fn commit(&self) {
        // SAFETY: the device's own commit.
        let _ = unsafe { self.device.Commit() };
    }

    /// The tree shown over the window (or taken away: the window's swapchain shows again).
    fn show(&self, shown: bool) {
        if self.shown.swap(shown, Ordering::AcqRel) == shown {
            return;
        }
        // SAFETY: the target's root set or taken away.
        let _ = unsafe {
            if shown { self.target.SetRoot(&self.root) } else { self.target.SetRoot(None::<&IDCompositionVisual>) }
        };
        self.commit();
    }
}

/// A window's composition, made as its first native layer is: shared by its layers and the render thread's sink.
#[derive(Clone, Default)]
pub(super) struct CompositionSlot(Arc<Mutex<Option<Arc<Composition>>>>);

impl CompositionSlot {
    fn get(&self) -> Option<Arc<Composition>> {
        self.0.lock().unwrap_or_else(|e| e.into_inner()).clone()
    }

    /// The window's composition, made for `hwnd` the first time.
    fn get_or_make(&self, hwnd: HWND) -> Option<Arc<Composition>> {
        let mut slot = self.0.lock().unwrap_or_else(|e| e.into_inner());
        if slot.is_none() {
            *slot = Composition::new(hwnd, false).map(Arc::new);
            if slot.is_none() {
                crate::system::log("kompoz: Windows: no DirectComposition target for the window: no native layer");
            }
        }
        slot.clone()
    }

    /// (stage 20) The window shown through DirectComposition whole, from now on (a transparent window, made without a
    /// redirection surface): whether its tree could be made (none: DirectComposition isn't there, as under wine).
    pub(super) fn make_whole(&self, hwnd: HWND) -> bool {
        let made = Composition::new(hwnd, true).map(Arc::new);
        let whole = made.is_some();
        *self.0.lock().unwrap_or_else(|e| e.into_inner()) = made;
        whole
    }

    /// The window's tree let go of (the window closed).
    pub(super) fn clear(&self) {
        self.0.lock().unwrap_or_else(|e| e.into_inner()).take();
    }

    /// Whether the window is shown through DirectComposition whole ([`make_whole`](Self::make_whole)).
    pub(super) fn whole(&self) -> bool {
        self.get().is_some_and(|c| c.whole)
    }

    /// The window's frames' sink (the render thread's).
    pub(super) fn sink(&self) -> Box<dyn FrameSink> {
        Box::new(CompositionSink { slot: self.clone(), d3d: None, swapchain: None, shared: Vec::new() })
    }

    /// A native layer under the window's content (the window's composition made the first time).
    pub(super) fn layer(&self, hwnd: HWND) -> Option<WinLayer> {
        WinLayer::new(self.get_or_make(hwnd)?)
    }
}

/// A native layer: a visual under the UI's, its content a player's swapchain.
pub(super) struct WinLayer {
    composition: Arc<Composition>,
    visual: IDCompositionVisual2,
    bounds: Cell<Option<IntRect>>,
    visible: Cell<Option<IntRect>>,
}

impl WinLayer {
    fn new(composition: Arc<Composition>) -> Option<WinLayer> {
        // SAFETY: a visual of the composition's device, added under the UI's (hidden: clipped to nothing until
        // placed).
        let visual = unsafe {
            let visual = composition.device.CreateVisual().ok()?;
            visual.SetClip2(&D2D_RECT_F::default()).ok()?;
            composition.root.AddVisual(&visual, false, &composition.ui).ok()?;
            visual
        };
        composition.layers.fetch_add(1, Ordering::AcqRel);
        composition.commit();
        Some(WinLayer { composition, visual, bounds: Cell::new(None), visible: Cell::new(None) })
    }

    /// The visual at the layer's place, clipped to its visible part (nothing: hidden).
    fn lay_out(&self) {
        let Some(b) = self.bounds.get() else { return };
        let clip = match self.visible.get().filter(|v| v.right > v.left && v.bottom > v.top) {
            Some(v) => {
                D2D_RECT_F { left: v.left as f32, top: v.top as f32, right: v.right as f32, bottom: v.bottom as f32 }
            }
            None => D2D_RECT_F::default(),
        };
        // SAFETY: setters of our visual.
        unsafe {
            let _ = self.visual.SetOffsetX2(b.left as f32);
            let _ = self.visual.SetOffsetY2(b.top as f32);
            let _ = self.visual.SetClip2(&clip);
        }
        self.composition.commit();
    }
}

impl NativeLayer for WinLayer {
    fn handle(&self) -> NativeLayerHandle {
        NativeLayerHandle::DirectComposition {
            device: self.composition.device.as_raw() as usize,
            visual: self.visual.as_raw() as usize,
        }
    }

    fn place(&self, bounds: IntRect, visible: Option<IntRect>) {
        self.bounds.set(Some(bounds));
        self.visible.set(visible);
        self.lay_out();
    }

    fn size(&self) -> (i32, i32) {
        match (self.bounds.get(), self.visible.get()) {
            (Some(b), Some(_)) => (b.width(), b.height()),
            _ => (0, 0),
        }
    }
}

impl Drop for WinLayer {
    fn drop(&mut self) {
        // SAFETY: our visual out of the root (its content let go with it).
        let _ = unsafe { self.composition.root.RemoveVisual(&self.visual) };
        self.composition.layers.fetch_sub(1, Ordering::AcqRel);
        self.composition.commit();
    }
}

/// The Direct3D 11 device the UI's swapchain is made on: the renderer's adapter's (by its LUID) where it shares
/// textures, else the system's (WARP where there is no hardware one).
struct D3d {
    device: ID3D11Device,
    context: ID3D11DeviceContext,
    luid: Option<[u8; 8]>,
    /// The LUID it was made for (another one asked: made again).
    asked: Option<[u8; 8]>,
    done: ID3D11Query,
}

impl D3d {
    fn new(luid: Option<[u8; 8]>) -> Option<D3d> {
        let levels = [D3D_FEATURE_LEVEL_11_0, D3D_FEATURE_LEVEL_10_0];
        let adapter = luid.and_then(adapter_of);
        let mut tries: Vec<(Option<IDXGIAdapter1>, D3D_DRIVER_TYPE)> = Vec::new();
        if let Some(adapter) = adapter.clone() {
            tries.push((Some(adapter), D3D_DRIVER_TYPE_UNKNOWN));
        }
        tries.push((None, D3D_DRIVER_TYPE_HARDWARE));
        tries.push((None, D3D_DRIVER_TYPE_WARP));
        for (adapter, driver) in tries {
            let shares = adapter.is_some();
            let (mut device, mut context) = (None, None);
            // SAFETY: out pointers written by the call.
            let _ = unsafe {
                D3D11CreateDevice(
                    adapter.as_deref(),
                    driver,
                    HMODULE::default(),
                    D3D11_CREATE_DEVICE_BGRA_SUPPORT,
                    Some(&levels),
                    D3D11_SDK_VERSION,
                    Some(&mut device),
                    None,
                    Some(&mut context),
                )
            };
            let (Some(device), Some(context)) = (device, context) else { continue };
            let mut done = None;
            // SAFETY: a query of the device's.
            let _ = unsafe {
                device.CreateQuery(&D3D11_QUERY_DESC { Query: D3D11_QUERY_EVENT, MiscFlags: 0 }, Some(&mut done))
            };
            let Some(done) = done else { continue };
            return Some(D3d { device, context, luid: if shares { luid } else { None }, asked: luid, done });
        }
        None
    }

    /// Until the device's work so far is done (a second at most).
    fn wait(&self) {
        // SAFETY: the query is the device's; End then GetData until it is done (S_FALSE: not yet — the raw call, the
        // binding wouldn't tell it from S_OK).
        unsafe {
            self.context.End(&self.done);
            let deadline = Instant::now() + Duration::from_secs(1);
            while (Interface::vtable(&self.context).GetData)(
                Interface::as_raw(&self.context),
                Interface::as_raw(&self.done),
                std::ptr::null_mut(),
                0,
                0,
            ) != HRESULT(0)
                && Instant::now() < deadline
            {
                std::thread::yield_now();
            }
        }
    }
}

/// The adapter whose LUID is `luid`.
fn adapter_of(luid: [u8; 8]) -> Option<IDXGIAdapter1> {
    // SAFETY: a factory of our own, its adapters enumerated until one matches.
    unsafe {
        let factory: IDXGIFactory1 = CreateDXGIFactory1().ok()?;
        (0..16).map_while(|i| factory.EnumAdapters1(i).ok()).find(|a| {
            a.GetDesc1().is_ok_and(|d| {
                let l = d.AdapterLuid;
                let mut bytes = [0u8; 8];
                bytes[..4].copy_from_slice(&l.LowPart.to_ne_bytes());
                bytes[4..].copy_from_slice(&l.HighPart.to_ne_bytes());
                bytes == luid
            })
        })
    }
}

/// The UI's composition swapchain and what it is.
struct UiSwapchain {
    swapchain: IDXGISwapChain1,
    size: (i32, i32),
    format: DXGI_FORMAT,
}

/// The render thread's sink: the UI's frames into a composition swapchain, the UI visual's content.
struct CompositionSink {
    slot: CompositionSlot,
    d3d: Option<D3d>,
    swapchain: Option<UiSwapchain>,
    /// The textures shared with the renderer (their NT handles closed as they go).
    shared: Vec<(ID3D11Texture2D, usize)>,
}

impl CompositionSink {
    fn drop_shared(&mut self) {
        for (_, handle) in self.shared.drain(..) {
            // SAFETY: our handle, closed once.
            let _ = unsafe { CloseHandle(HANDLE(handle as *mut std::ffi::c_void)) };
        }
    }

    /// The UI's swapchain `w` × `h` in `format` (made, or its buffers resized), the UI visual's content.
    fn swapchain_for(&mut self, w: i32, h: i32, format: DXGI_FORMAT) -> Option<()> {
        let composition = self.slot.get()?;
        let d3d = self.d3d.as_ref()?;
        if let Some(s) = self.swapchain.as_mut()
            && s.format == format
        {
            if s.size != (w, h) {
                // SAFETY: no reference to its buffers is held (each taken only for a copy).
                unsafe {
                    s.swapchain.ResizeBuffers(0, w as u32, h as u32, format, DXGI_SWAP_CHAIN_FLAG(0)).ok()?;
                }
                s.size = (w, h);
            }
            return Some(());
        }
        let desc = DXGI_SWAP_CHAIN_DESC1 {
            Width: w as u32,
            Height: h as u32,
            Format: format,
            SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
            BufferUsage: DXGI_USAGE_RENDER_TARGET_OUTPUT,
            BufferCount: 2,
            Scaling: DXGI_SCALING_STRETCH,
            SwapEffect: DXGI_SWAP_EFFECT_FLIP_SEQUENTIAL,
            AlphaMode: DXGI_ALPHA_MODE_PREMULTIPLIED,
            ..Default::default()
        };
        // SAFETY: the device's factory (its adapter's parent); a swapchain for composition, the UI visual's content.
        let swapchain = unsafe {
            let dxgi: IDXGIDevice = d3d.device.cast().ok()?;
            let factory: IDXGIFactory2 = dxgi.GetAdapter().ok()?.GetParent().ok()?;
            let swapchain = factory.CreateSwapChainForComposition(&d3d.device, &desc, None).ok()?;
            composition.ui.SetContent(&swapchain).ok()?;
            swapchain
        };
        composition.commit();
        self.swapchain = Some(UiSwapchain { swapchain, size: (w, h), format });
        Some(())
    }

    /// The swapchain presented (the frame in its back buffer), the tree shown.
    fn present(&mut self) {
        let Some(s) = &self.swapchain else { return };
        // SAFETY: a present of our swapchain (vsync'ed: the render thread paces with it).
        let _ = unsafe { s.swapchain.Present(1, DXGI_PRESENT(0)) };
        if let Some(composition) = self.slot.get() {
            composition.show(true);
        }
    }
}

impl FrameSink for CompositionSink {
    fn active(&mut self) -> bool {
        self.slot.get().is_some_and(|c| c.whole || c.layers.load(Ordering::Acquire) > 0)
    }

    fn only(&mut self) -> bool {
        self.slot.whole()
    }

    fn shared_targets(&mut self, luid: Option<[u8; 8]>, width: i32, height: i32, bgra: bool) -> Vec<usize> {
        self.drop_shared();
        if self.d3d.as_ref().is_none_or(|d| d.asked != luid && luid.is_some()) {
            self.swapchain = None;
            self.d3d = D3d::new(luid);
        }
        let Some(device_luid) = self.d3d.as_ref().map(|d| d.luid) else { return Vec::new() };
        // (Read back frames are RGBA; shared ones the renderer's order.)
        let shares = device_luid.is_some() && luid.is_some();
        let format = if shares && bgra { DXGI_FORMAT_B8G8R8A8_UNORM } else { DXGI_FORMAT_R8G8B8A8_UNORM };
        if self.swapchain_for(width, height, format).is_none() {
            crate::system::log("kompoz: Windows: the window's composition swapchain can't be made");
            return Vec::new();
        }
        let Some(d3d) = self.d3d.as_ref().filter(|_| shares) else { return Vec::new() };
        let desc = D3D11_TEXTURE2D_DESC {
            Width: width as u32,
            Height: height as u32,
            MipLevels: 1,
            ArraySize: 1,
            Format: format,
            SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
            Usage: D3D11_USAGE_DEFAULT,
            BindFlags: (D3D11_BIND_RENDER_TARGET.0 | D3D11_BIND_SHADER_RESOURCE.0) as u32,
            CPUAccessFlags: 0,
            MiscFlags: (D3D11_RESOURCE_MISC_SHARED.0 | D3D11_RESOURCE_MISC_SHARED_NTHANDLE.0) as u32,
        };
        for _ in 0..2 {
            let mut texture = None;
            // SAFETY: a texture of the device's, shared with an NT handle (ours: closed as it goes).
            let made = unsafe {
                d3d.device.CreateTexture2D(&desc, None, Some(&mut texture)).ok().and(texture).and_then(|t| {
                    let handle = t
                        .cast::<IDXGIResource1>()
                        .ok()?
                        .CreateSharedHandle(None, DXGI_SHARED_RESOURCE_READ.0 | DXGI_SHARED_RESOURCE_WRITE.0, None)
                        .ok()?;
                    Some((t, handle.0 as usize))
                })
            };
            match made {
                Some(made) => self.shared.push(made),
                None => {
                    self.drop_shared();
                    return Vec::new();
                }
            }
        }
        self.shared.iter().map(|(_, h)| *h).collect()
    }

    fn show_shared(&mut self, index: usize) {
        let (Some(d3d), Some(s), Some((texture, _))) = (&self.d3d, &self.swapchain, self.shared.get(index)) else {
            return;
        };
        // SAFETY: the back buffer (held only for the copy) and the shared texture the renderer finished drawing
        // into (its fence waited for); the copy waited for before the renderer draws into it again.
        unsafe {
            let Ok(buffer) = s.swapchain.GetBuffer::<ID3D11Texture2D>(0) else { return };
            d3d.context.CopyResource(&buffer, texture);
        }
        d3d.wait();
        self.present();
    }

    fn show_pixels(&mut self, width: i32, height: i32, rgba: &[u8]) {
        let (Some(d3d), Some(s)) = (&self.d3d, &self.swapchain) else { return };
        if s.size != (width, height) || rgba.len() < (width * height * 4) as usize {
            return;
        }
        // SAFETY: the back buffer (held only for the upload), `rgba` as big as it (checked above).
        unsafe {
            let Ok(buffer) = s.swapchain.GetBuffer::<ID3D11Texture2D>(0) else { return };
            d3d.context.UpdateSubresource(&buffer, 0, None, rgba.as_ptr().cast(), (width * 4) as u32, 0);
        }
        self.present();
    }

    fn swapchain_presented(&mut self) {
        if let Some(composition) = self.slot.get() {
            composition.show(false);
            // SAFETY: the UI visual's content let go of (the tree isn't shown).
            let _ = unsafe { composition.ui.SetContent(None::<&IUnknown>) };
            composition.commit();
        }
        self.swapchain = None;
        self.drop_shared();
    }
}

impl Drop for CompositionSink {
    fn drop(&mut self) {
        self.drop_shared();
    }
}

/// (stage 20) Whether DirectComposition makes a device here (Windows 8.1 and later; not wine's): asked once, before
/// a transparent window is made — made for DirectComposition (WS_EX_NOREDIRECTIONBITMAP, which can't be changed
/// after) or layered.
pub(super) fn available() -> bool {
    static AVAILABLE: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    // SAFETY: a device of our own, let go of at once.
    *AVAILABLE.get_or_init(|| unsafe { DCompositionCreateDevice2::<_, IDCompositionDesktopDevice>(None).is_ok() })
}
