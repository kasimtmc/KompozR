//! The page's pixels on Windows: what WebView2's composition controller draws into a visual of
//! Windows.UI.Composition, captured with Windows.Graphics.Capture (`GraphicsCaptureItem::CreateFromVisual`, Windows
//! 10 1903 and later) and read back from Direct3D 11 into the frames the WebView draws as any other content.
//!
//! One compositor and one Direct3D device for the UI thread (made at the first WebView, kept for the app's life);
//! the compositor needs a `DispatcherQueue` on its thread, made there unless the thread has one. Each WebView has a
//! visual of its own (a root holding the one WebView2 draws into — the root captured, so what WebView2 does to its
//! own visual is in the frames too) and a frame pool on the UI thread's queue: its frames arrive there.
//!
//! The two functions Windows' headers give that not every system has (`CreateDispatcherQueueController` of
//! CoreMessaging, `CreateDirect3D11DeviceFromDXGIDevice` of Direct3D 11) are looked up as they are first needed, so
//! that a program runs where they are missing (wine's): its WebViews then say pages can't be shown.

#![allow(unsafe_code)]

use ::windows::Foundation::TypedEventHandler;
use ::windows::Graphics::Capture::{Direct3D11CaptureFramePool, GraphicsCaptureItem, GraphicsCaptureSession};
use ::windows::Graphics::DirectX::Direct3D11::IDirect3DDevice;
use ::windows::Graphics::DirectX::DirectXPixelFormat;
use ::windows::Graphics::SizeInt32;
use ::windows::System::{DispatcherQueue, DispatcherQueueController};
use ::windows::UI::Composition::{Compositor, ContainerVisual};
use ::windows::Win32::Foundation::HMODULE;
use ::windows::Win32::Graphics::Direct3D::D3D_DRIVER_TYPE_HARDWARE;
use ::windows::Win32::Graphics::Direct3D::D3D_DRIVER_TYPE_WARP;
use ::windows::Win32::Graphics::Direct3D11::{
    D3D11_CPU_ACCESS_READ, D3D11_CREATE_DEVICE_BGRA_SUPPORT, D3D11_MAP_READ, D3D11_MAPPED_SUBRESOURCE,
    D3D11_SDK_VERSION, D3D11_TEXTURE2D_DESC, D3D11_USAGE_STAGING, D3D11CreateDevice, ID3D11Device, ID3D11DeviceContext,
    ID3D11Texture2D,
};
use ::windows::Win32::Graphics::Dxgi::IDXGIDevice;
use ::windows::Win32::System::LibraryLoader::{GetProcAddress, LoadLibraryW};
use ::windows::Win32::System::WinRT::Direct3D11::IDirect3DDxgiInterfaceAccess;
use ::windows::Win32::System::WinRT::{DQTAT_COM_STA, DQTYPE_THREAD_CURRENT, DispatcherQueueOptions};
use ::windows_core::{HRESULT, IInspectable, Interface, PCSTR, PCWSTR};
use kompoz_webview::engine::WebFrame;
use std::cell::RefCell;
use std::ffi::c_void;
use std::rc::Rc;

/// What draws the pages into frames on the UI thread: its compositor and its Direct3D device.
pub(super) struct Graphics {
    /// The thread's dispatcher queue, when it is ours (kept: the compositor's events come through it).
    _queue: Option<DispatcherQueueController>,
    compositor: Compositor,
    d3d: ID3D11Device,
    context: ID3D11DeviceContext,
    device: IDirect3DDevice,
}

kompoz_runtime::tls::thread_local! {
    /// The UI thread's graphics: made at the first call (none where capture can't be had, never asked again).
    static GRAPHICS: RefCell<Option<Option<Rc<Graphics>>>> = const { RefCell::new(None) };
}

/// The UI thread's graphics (none: no capture of visuals here — before Windows 10 1903, or wine's).
pub(super) fn graphics() -> Option<Rc<Graphics>> {
    GRAPHICS.with(|g| g.borrow_mut().get_or_insert_with(|| make_graphics().map(Rc::new)).clone())
}

/// A function of a system library, looked up by its name.
fn system_function(library: &str, name: &std::ffi::CStr) -> Option<unsafe extern "system" fn() -> isize> {
    let wide: Vec<u16> = library.encode_utf16().chain(std::iter::once(0)).collect();
    // SAFETY: a system library loaded (kept for the process's life), the name 0-terminated.
    unsafe {
        let module: HMODULE = LoadLibraryW(PCWSTR(wide.as_ptr())).ok()?;
        GetProcAddress(module, PCSTR(name.as_ptr().cast()))
    }
}

type CreateDispatcherQueueControllerFn = unsafe extern "system" fn(DispatcherQueueOptions, *mut *mut c_void) -> HRESULT;
type CreateDirect3D11DeviceFromDxgiDeviceFn = unsafe extern "system" fn(*mut c_void, *mut *mut c_void) -> HRESULT;

fn make_graphics() -> Option<Graphics> {
    if !GraphicsCaptureSession::IsSupported().unwrap_or(false) {
        return None;
    }
    // (the compositor needs a dispatcher queue on its thread: this one's, else one made here)
    let queue = match DispatcherQueue::GetForCurrentThread() {
        Ok(_) => None,
        Err(_) => {
            let make = system_function("CoreMessaging.dll", c"CreateDispatcherQueueController")?;
            // SAFETY: the function's own signature (DispatcherQueue.h's).
            let make: CreateDispatcherQueueControllerFn = unsafe { std::mem::transmute(make) };
            let options = DispatcherQueueOptions {
                dwSize: std::mem::size_of::<DispatcherQueueOptions>() as u32,
                threadType: DQTYPE_THREAD_CURRENT,
                apartmentType: DQTAT_COM_STA,
            };
            let mut p = std::ptr::null_mut();
            // SAFETY: the options as the function takes them; its out pointer handed over (owned here).
            unsafe { make(options, &mut p) }.ok().ok()?;
            // SAFETY: as above.
            Some(unsafe { DispatcherQueueController::from_raw(p) })
        }
    };
    let compositor = Compositor::new().ok()?;
    let (mut d3d, mut context) = (None, None);
    for driver in [D3D_DRIVER_TYPE_HARDWARE, D3D_DRIVER_TYPE_WARP] {
        // SAFETY: out pointers written by the call (BGRA: what capture's surfaces are).
        let made = unsafe {
            D3D11CreateDevice(
                None,
                driver,
                HMODULE::default(),
                D3D11_CREATE_DEVICE_BGRA_SUPPORT,
                None,
                D3D11_SDK_VERSION,
                Some(&mut d3d),
                None,
                Some(&mut context),
            )
        };
        if made.is_ok() && d3d.is_some() {
            break;
        }
    }
    let (d3d, context) = (d3d?, context?);
    let dxgi = d3d.cast::<IDXGIDevice>().ok()?;
    let wrap = system_function("d3d11.dll", c"CreateDirect3D11DeviceFromDXGIDevice")?;
    // SAFETY: the function's own signature (windows.graphics.directx.direct3d11.interop.h's).
    let wrap: CreateDirect3D11DeviceFromDxgiDeviceFn = unsafe { std::mem::transmute(wrap) };
    let mut p = std::ptr::null_mut();
    // SAFETY: the DXGI device lent for the call; the WinRT device handed over (owned here).
    unsafe { wrap(dxgi.as_raw(), &mut p) }.ok().ok()?;
    // SAFETY: as above.
    let device = unsafe { IInspectable::from_raw(p) }.cast::<IDirect3DDevice>().ok()?;
    Some(Graphics { _queue: queue, compositor, d3d, context, device })
}

/// One WebView's capture: its visuals, the item made of them, and once it has a size its frame pool and session.
pub(super) struct Capture {
    root: ContainerVisual,
    content: ContainerVisual,
    item: GraphicsCaptureItem,
    pool: Option<(Direct3D11CaptureFramePool, GraphicsCaptureSession, i64)>,
    size: (i32, i32),
    staging: Option<(ID3D11Texture2D, u32, u32)>,
    /// The last frame told (frames come unchanged too: told only as they change).
    last: Option<WebFrame>,
}

/// What a frame pool calls as frames arrive (on the UI thread's dispatcher queue).
pub(super) type OnFrame = Box<dyn Fn() + Send>;

impl Capture {
    /// A WebView's visuals and their capture item.
    pub(super) fn new(g: &Graphics) -> Option<Capture> {
        let root = g.compositor.CreateContainerVisual().ok()?;
        let content = g.compositor.CreateContainerVisual().ok()?;
        root.Children().ok()?.InsertAtTop(&content).ok()?;
        let item = GraphicsCaptureItem::CreateFromVisual(&root).ok()?;
        Some(Capture { root, content, item, pool: None, size: (0, 0), staging: None, last: None })
    }

    /// The visual WebView2 draws into (its `RootVisualTarget`).
    pub(super) fn target(&self) -> &ContainerVisual {
        &self.content
    }

    /// The page `width`×`height` px: its visuals that size, the frames too (the pool made, or made again at it, its
    /// arrivals to `on_frame`).
    pub(super) fn resize(&mut self, g: &Graphics, width: i32, height: i32, on_frame: impl FnOnce() -> OnFrame) {
        if width <= 0 || height <= 0 || self.size == (width, height) {
            return;
        }
        self.size = (width, height);
        let size = windows_numerics::Vector2 { X: width as f32, Y: height as f32 };
        let _ = self.root.SetSize(size);
        let _ = self.content.SetSize(size);
        let pixels = SizeInt32 { Width: width, Height: height };
        let format = DirectXPixelFormat::B8G8R8A8UIntNormalized;
        if let Some((pool, _, _)) = &self.pool {
            let _ = pool.Recreate(&g.device, format, 2, pixels);
            return;
        }
        let Ok(pool) = Direct3D11CaptureFramePool::Create(&g.device, format, 2, pixels) else { return };
        let on_frame = on_frame();
        let handler = TypedEventHandler::<Direct3D11CaptureFramePool, IInspectable>::new(move |_, _| {
            on_frame();
            Ok(())
        });
        let Ok(token) = pool.FrameArrived(&handler) else { return };
        let Ok(session) = pool.CreateCaptureSession(&self.item) else { return };
        // (neither the mouse's cursor in the frames nor a border around what is captured: Windows 10 2004 and 11's
        // settings, failing quietly before them)
        let _ = session.SetIsCursorCaptureEnabled(false);
        let _ = session.SetIsBorderRequired(false);
        if session.StartCapture().is_ok() {
            self.pool = Some((pool, session, token));
        }
    }

    /// The frame that arrived, as premultiplied RGBA cut to the page's size, if it differs from the last one told.
    pub(super) fn take_frame(&mut self, g: &Graphics) -> Option<WebFrame> {
        let (pool, _, _) = self.pool.as_ref()?;
        let frame = pool.TryGetNextFrame().ok()?;
        let read = self.read(g, &frame);
        // (its surface back to the pool at once)
        let _ = frame.Close();
        let rgba = read?;
        if self.last.as_ref() == Some(&rgba) {
            return None;
        }
        self.last = Some(rgba.clone());
        Some(rgba)
    }

    /// A captured frame's pixels, copied out of the GPU (BGRA there).
    fn read(&mut self, g: &Graphics, frame: &::windows::Graphics::Capture::Direct3D11CaptureFrame) -> Option<WebFrame> {
        let access = frame.Surface().ok()?.cast::<IDirect3DDxgiInterfaceAccess>().ok()?;
        // SAFETY: the surface's texture, referenced while it is used.
        let texture: ID3D11Texture2D = unsafe { access.GetInterface() }.ok()?;
        let mut desc = D3D11_TEXTURE2D_DESC::default();
        // SAFETY: the description written.
        unsafe { texture.GetDesc(&mut desc) };
        let content = frame.ContentSize().ok()?;
        let w = (desc.Width as i32).min(content.Width).min(self.size.0);
        let h = (desc.Height as i32).min(content.Height).min(self.size.1);
        if w <= 0 || h <= 0 {
            return None;
        }
        if self.staging.as_ref().is_none_or(|(_, sw, sh)| (*sw, *sh) != (desc.Width, desc.Height)) {
            let staging_desc = D3D11_TEXTURE2D_DESC {
                Usage: D3D11_USAGE_STAGING,
                BindFlags: 0,
                CPUAccessFlags: D3D11_CPU_ACCESS_READ.0 as u32,
                MiscFlags: 0,
                ..desc
            };
            let mut staging = None;
            // SAFETY: a texture made of a description, written to the out pointer.
            unsafe { g.d3d.CreateTexture2D(&staging_desc, None, Some(&mut staging)) }.ok()?;
            self.staging = Some((staging?, desc.Width, desc.Height));
        }
        let (staging, _, _) = self.staging.as_ref()?;
        let mut mapped = D3D11_MAPPED_SUBRESOURCE::default();
        // SAFETY: the device's immediate context, on its thread: the copy, then the staging texture mapped to read
        // (its rows `RowPitch` apart, `h` of them at least `w * 4` bytes), unmapped after.
        unsafe {
            g.context.CopyResource(staging, &texture);
            g.context.Map(staging, 0, D3D11_MAP_READ, 0, Some(&mut mapped)).ok()?;
        }
        let pitch = mapped.RowPitch as usize;
        let (wu, hu) = (w as usize, h as usize);
        let mut rgba = vec![0u8; wu * hu * 4];
        // SAFETY: as above: the mapped rows, read while mapped.
        let data = unsafe { std::slice::from_raw_parts(mapped.pData as *const u8, pitch * (hu - 1) + wu * 4) };
        for y in 0..hu {
            let row = &data[y * pitch..y * pitch + wu * 4];
            let out = &mut rgba[y * wu * 4..(y + 1) * wu * 4];
            for (o, i) in out.as_chunks_mut::<4>().0.iter_mut().zip(row.as_chunks::<4>().0) {
                *o = [i[2], i[1], i[0], i[3]];
            }
        }
        // SAFETY: as above.
        unsafe { g.context.Unmap(staging, 0) };
        Some(WebFrame { width: w, height: h, rgba })
    }
}

impl Drop for Capture {
    fn drop(&mut self) {
        if let Some((pool, session, token)) = self.pool.take() {
            let _ = pool.RemoveFrameArrived(token);
            let _ = session.Close();
            let _ = pool.Close();
        }
    }
}
