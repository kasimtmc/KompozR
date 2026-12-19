//! Where a session's frames go: the shared texture they are transferred into, the native surface's target and
//! the session's own, and the wait for the renderer's link.

use super::*;

impl Target {
    pub(super) fn new(device: &Device, shape: (u32, u32, bool, bool)) -> Option<Target> {
        static NEXT: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);
        let (w, h, hdr, shared) = shape;
        let mut desc = D3D11_TEXTURE2D_DESC {
            Width: w,
            Height: h,
            MipLevels: 1,
            ArraySize: 1,
            Format: if hdr { DXGI_FORMAT_R16G16B16A16_FLOAT } else { DXGI_FORMAT_R8G8B8A8_UNORM },
            SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
            Usage: D3D11_USAGE_DEFAULT,
            BindFlags: (D3D11_BIND_RENDER_TARGET.0 | D3D11_BIND_SHADER_RESOURCE.0) as u32,
            CPUAccessFlags: 0,
            MiscFlags: if shared {
                (D3D11_RESOURCE_MISC_SHARED.0 | D3D11_RESOURCE_MISC_SHARED_NTHANDLE.0) as u32
            } else {
                0
            },
        };
        let (mut texture, mut staging, mut done) = (None, None, None);
        // SAFETY: a texture and a query made on the shared device, out pointers written.
        unsafe {
            device.device.CreateTexture2D(&desc, None, Some(&mut texture)).ok()?;
            device
                .device
                .CreateQuery(&D3D11_QUERY_DESC { Query: D3D11_QUERY_EVENT, MiscFlags: 0 }, Some(&mut done))
                .ok()?;
        }
        let texture = texture?;
        let mut handle = ::windows::Win32::Foundation::HANDLE::default();
        if shared {
            // SAFETY: the texture was made shared with an NT handle; the handle is ours (closed by drop).
            handle = unsafe {
                texture
                    .cast::<IDXGIResource1>()
                    .ok()?
                    .CreateSharedHandle(None, DXGI_SHARED_RESOURCE_READ.0, None)
                    .ok()?
            };
        } else {
            desc.Usage = D3D11_USAGE_STAGING;
            desc.BindFlags = 0;
            desc.MiscFlags = 0;
            desc.CPUAccessFlags = D3D11_CPU_ACCESS_READ.0 as u32;
            // SAFETY: as above.
            unsafe { device.device.CreateTexture2D(&desc, None, Some(&mut staging)) }.ok()?;
        }
        Some(Target {
            texture,
            staging,
            handle,
            done: done?,
            busy: Arc::new(AtomicBool::new(false)),
            shape,
            id: NEXT.fetch_add(1, Ordering::Relaxed) << 8,
        })
    }
}

impl Drop for Target {
    fn drop(&mut self) {
        if !self.handle.is_invalid() && !self.handle.0.is_null() {
            // SAFETY: the texture's shared handle, ours, closed once (an import made of it keeps the memory).
            let _ = unsafe { ::windows::Win32::Foundation::CloseHandle(self.handle) };
        }
    }
}

// SAFETY: as the device's: Direct3D 11 objects of a multithread-protected device, used under the session's lock.
unsafe impl Send for Target {}

/// (stage 18) How long a session whose frames come from the link holds its last (or shows none yet) while the engine
/// has a frame the link has none for: then the engine's is shown until the link's come again — the decoder gave
/// the video effect no frame at all, or stopped giving them. (A loop's or a seek's flush is a few frames' wait.)
pub(super) const STARVED: Duration = Duration::from_millis(300);

impl LinkWait {
    /// At a tick of the engine's: whether the link's frames are shown (`supplies`: the link gives the session's
    /// frames), and the time of the engine's frame to show now if the wait just ran out (`pushed_since`: whether
    /// the link has had a frame since a moment).
    pub(super) fn tick(&mut self, supplies: bool, pushed_since: impl Fn(Instant) -> bool) -> (bool, Option<i64>) {
        if !supplies {
            *self = LinkWait::default();
            return (false, None);
        }
        let mut ran_out = None;
        if !self.fallback
            && let Some((since, at)) = self.waiting
            && since.elapsed() >= STARVED
            && !pushed_since(since)
        {
            self.fallback = true;
            ran_out = Some(at);
        }
        (!self.fallback, ran_out)
    }

    /// The engine's frame at `pts` shown or held: a frame of the link's for it (`linked`) ends the wait (and the
    /// fallback: whether it did, returned); a new time the link has none for (`held`: not the time of the frame
    /// shown) starts it, or carries it on.
    pub(super) fn shown(&mut self, pts: i64, linked: bool, held: bool) -> bool {
        if linked {
            let was = self.fallback;
            *self = LinkWait::default();
            return was;
        }
        if held {
            self.waiting = Some((self.waiting.map_or_else(Instant::now, |(since, _)| since), pts));
        }
        false
    }
}

/// (stage 18) The size of the buffers the engine's frames of a `video` (its size as shown, px) are transferred into
/// for a layer `layer` px, the compositor scaling them to it: the layer's own where the shapes agree (to a pixel: one
/// to one), else the video's shape (`TransferVideoFrame` letterboxes into another) — at the video's own size, but
/// never past what covers the layer (only scaled down to it there) nor under what fits in it (only scaled up).
pub(super) fn engine_buffer(layer: (u32, u32), video: (u32, u32)) -> (u32, u32) {
    let (lw, lh) = (f64::from(layer.0.max(1)), f64::from(layer.1.max(1)));
    let (vw, vh) = (f64::from(video.0.max(1)), f64::from(video.1.max(1)));
    if (lw * vh / vw - lh).abs() <= 1.0 || (lh * vw / vh - lw).abs() <= 1.0 {
        return (layer.0.max(1), layer.1.max(1));
    }
    let (fits, covers) = ((lw / vw).min(lh / vh), (lw / vw).max(lh / vh));
    let scale = 1.0f64.clamp(fits, covers);
    let side = |v: f64| ((v * scale).round() as u32).clamp(1, 16_384);
    (side(vw), side(vh))
}

impl Drop for OwnTarget {
    fn drop(&mut self) {
        if let Some(r) = layer_renderer() {
            r.forget(ExternalTarget::D3D11(self.handle.0 as usize));
        }
        // SAFETY: the texture's shared handle, ours, closed once (after the renderer let go of its import).
        let _ = unsafe { ::windows::Win32::Foundation::CloseHandle(self.handle) };
    }
}

impl OwnTarget {
    /// A texture `w` × `h` (half floats where `hdr`, else BGRA) the renderer can draw into.
    pub(super) fn new(device: &Device, (w, h, hdr): (u32, u32, bool)) -> Option<OwnTarget> {
        let desc = D3D11_TEXTURE2D_DESC {
            Width: w,
            Height: h,
            MipLevels: 1,
            ArraySize: 1,
            Format: if hdr { DXGI_FORMAT_R16G16B16A16_FLOAT } else { DXGI_FORMAT_B8G8R8A8_UNORM },
            SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
            Usage: D3D11_USAGE_DEFAULT,
            BindFlags: (D3D11_BIND_RENDER_TARGET.0 | D3D11_BIND_SHADER_RESOURCE.0) as u32,
            CPUAccessFlags: 0,
            MiscFlags: (D3D11_RESOURCE_MISC_SHARED.0 | D3D11_RESOURCE_MISC_SHARED_NTHANDLE.0) as u32,
        };
        let mut texture = None;
        // SAFETY: a shared texture made on the engine's device, its NT handle ours (closed when it goes).
        unsafe {
            device.device.CreateTexture2D(&desc, None, Some(&mut texture)).ok()?;
            let texture = texture?;
            let handle = texture
                .cast::<IDXGIResource1>()
                .ok()?
                .CreateSharedHandle(None, DXGI_SHARED_RESOURCE_READ.0 | DXGI_SHARED_RESOURCE_WRITE.0, None)
                .ok()?;
            Some(OwnTarget { texture, handle, shape: (w, h, hdr) })
        }
    }
}

/// (stage 18) The renderer the native layers' frames are drawn with (KompozR's, on the GPU: its colours, LUTs and
/// tone mapping), made at the first frame one shows; none without a Vulkan device.
fn layer_renderer() -> Option<&'static VideoLayerRenderer> {
    static RENDERER: OnceLock<Option<VideoLayerRenderer>> = OnceLock::new();
    RENDERER.get_or_init(VideoLayerRenderer::spawn).as_ref()
}

impl Drop for NativeTarget {
    fn drop(&mut self) {
        // SAFETY: our visual (the swapchain's) taken out of the layer's (DirectComposition's objects are
        // free-threaded), committed.
        unsafe {
            let _ = self.content.SetContent(None::<&::windows_core::IUnknown>);
            let _ = self.layer.RemoveVisual(&self.content);
            let _ = self.device.Commit();
        }
    }
}

impl NativeTarget {
    /// A swapchain on `device` (the engine's), `size` px, the content of a visual of ours under the layer's `visual`
    /// (committed by `composition`).
    pub(super) fn new(device: &Device, composition: usize, visual: usize, size: (u32, u32)) -> Option<NativeTarget> {
        use ::windows::Win32::Graphics::DirectComposition::{
            DCOMPOSITION_BITMAP_INTERPOLATION_MODE_LINEAR, DCOMPOSITION_BORDER_MODE_HARD,
        };
        let buffer = (size.0.max(1), size.1.max(1));
        let desc = DXGI_SWAP_CHAIN_DESC1 {
            Width: buffer.0,
            Height: buffer.1,
            Format: ::windows::Win32::Graphics::Dxgi::Common::DXGI_FORMAT_B8G8R8A8_UNORM,
            SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
            BufferUsage: DXGI_USAGE_RENDER_TARGET_OUTPUT,
            BufferCount: 2,
            Scaling: DXGI_SCALING_STRETCH,
            SwapEffect: DXGI_SWAP_EFFECT_FLIP_SEQUENTIAL,
            AlphaMode: ::windows::Win32::Graphics::Dxgi::Common::DXGI_ALPHA_MODE_IGNORE,
            ..Default::default()
        };
        // SAFETY: the engine's device's factory (its adapter's parent), a swapchain for composition set as the
        // content of a visual of ours added under the layer's (the visual and its device alive while the layer is:
        // the composable tells none before it goes) — scaled smoothly, its edges hard (nothing under it blended in
        // where it is scaled) —, committed.
        unsafe {
            let dxgi: IDXGIDevice = device.device.cast().ok()?;
            let factory: IDXGIFactory2 = dxgi.GetAdapter().ok()?.GetParent().ok()?;
            let swapchain = factory.CreateSwapChainForComposition(&device.device, &desc, None).ok()?;
            let raw = composition as *mut std::ffi::c_void;
            let composition = IDCompositionDesktopDevice::from_raw_borrowed(&raw)?.clone();
            let raw_visual = visual as *mut std::ffi::c_void;
            let layer = IDCompositionVisual2::from_raw_borrowed(&raw_visual)?.clone();
            let content = composition.CreateVisual().ok()?;
            content.SetBitmapInterpolationMode(DCOMPOSITION_BITMAP_INTERPOLATION_MODE_LINEAR).ok()?;
            content.SetBorderMode(DCOMPOSITION_BORDER_MODE_HARD).ok()?;
            content.SetContent(&swapchain).ok()?;
            layer
                .AddVisual(&content, false, None::<&::windows::Win32::Graphics::DirectComposition::IDCompositionVisual>)
                .ok()?;
            composition.Commit().ok()?;
            Some(NativeTarget {
                visual,
                size,
                swapchain,
                buffer,
                scale: (1.0, 1.0),
                layer,
                device: composition,
                content,
                dirty: true,
                hdr: false,
                own: None,
                last_own: None,
            })
        }
    }

    /// The engine's current frame (`video`: its size as shown, `GetNativeVideoSize`'s) presented, the video's shape
    /// kept in a buffer of that shape ([`engine_buffer`]) the compositor scales to the layer.
    ///
    /// # Safety
    /// `engine` is the session's, under its lock.
    pub(super) unsafe fn present(&mut self, engine: &IMFMediaEngine, video: (u32, u32)) -> Option<()> {
        let scaled = self.shape(engine_buffer(self.size, video), false);
        let dst = RECT { left: 0, top: 0, right: self.buffer.0 as i32, bottom: self.buffer.1 as i32 };
        let src = MFVideoNormalizedRect { left: 0.0, top: 0.0, right: 1.0, bottom: 1.0 };
        let black = MFARGB { rgbBlue: 0, rgbGreen: 0, rgbRed: 0, rgbAlpha: 255 };
        // SAFETY: the swapchain's back buffer (held only for the transfer), the engine writing its frame into it,
        // then presented (vsync'ed: the render thread paces with it), the visual's new scale committed with it.
        unsafe {
            let buffer: ID3D11Texture2D = self.swapchain.GetBuffer(0).ok()?;
            engine.TransferVideoFrame(&buffer, Some(&src), &dst, Some(&black)).ok()?;
            drop(buffer);
            self.swapchain.Present(1, DXGI_PRESENT(0)).ok().ok()?;
            if scaled {
                let _ = self.device.Commit();
            }
        }
        self.dirty = false;
        Some(())
    }

    /// The layer resized: the frame shown scaled to it at once (committed), presented again (into buffers of the
    /// size it wants) with the next.
    pub(super) fn resize(&mut self, size: (u32, u32)) {
        if size != self.size {
            self.size = size;
            if self.place() {
                // SAFETY: a commit of the layer's device (free-threaded).
                let _ = unsafe { self.device.Commit() };
            }
        }
        self.dirty = true;
    }

    /// The buffers `buffer` px (made again if they aren't), scRGB half floats where `hdr`, else BGRA (SDR), and the
    /// visual scaled to the layer; true if the scale changed (committed by the caller once the frame is presented).
    fn shape(&mut self, buffer: (u32, u32), hdr: bool) -> bool {
        use ::windows::Win32::Graphics::Dxgi::Common::{
            DXGI_COLOR_SPACE_RGB_FULL_G10_NONE_P709, DXGI_COLOR_SPACE_RGB_FULL_G22_NONE_P709,
        };
        let buffer = (buffer.0.max(1), buffer.1.max(1));
        if buffer != self.buffer || hdr != self.hdr {
            let format = if hdr { DXGI_FORMAT_R16G16B16A16_FLOAT } else { DXGI_FORMAT_B8G8R8A8_UNORM };
            // SAFETY: no reference to the old buffers is held (each is taken only for a transfer or a copy); the
            // colour space set on the swapchain's newer interface.
            unsafe {
                if self.swapchain.ResizeBuffers(0, buffer.0, buffer.1, format, DXGI_SWAP_CHAIN_FLAG(0)).is_ok() {
                    self.buffer = buffer;
                }
                if let Ok(three) = self.swapchain.cast::<IDXGISwapChain3>() {
                    let _ = three.SetColorSpace1(if hdr {
                        DXGI_COLOR_SPACE_RGB_FULL_G10_NONE_P709
                    } else {
                        DXGI_COLOR_SPACE_RGB_FULL_G22_NONE_P709
                    });
                }
            }
            self.hdr = hdr;
        }
        self.place()
    }

    /// The swapchain's visual scaled from its buffers to the layer (not committed); true if the scale changed.
    fn place(&mut self) -> bool {
        let scale =
            (self.size.0.max(1) as f32 / self.buffer.0 as f32, self.size.1.max(1) as f32 / self.buffer.1 as f32);
        if scale == self.scale {
            return false;
        }
        let matrix = windows_numerics::Matrix3x2 { M11: scale.0, M12: 0.0, M21: 0.0, M22: scale.1, M31: 0.0, M32: 0.0 };
        // SAFETY: a setter of our visual, the matrix read during the call.
        if unsafe { self.content.SetTransform2(&matrix) }.is_err() {
            return false;
        }
        self.scale = scale;
        true
    }

    /// (stage 18) `frame` (KompozR's: a decoder's of its own, or one the colour transform applies to) drawn by the
    /// layers' renderer — its own colours, its LUT, HDR tone mapped each scene to its own peak for an SDR display or
    /// kept as scRGB light for an HDR one — filling the layer (buffers of its size, stretched as the renderer draws
    /// it), then presented. False where it can't be (no GPU, the texture not shared with it): the engine's frame is
    /// presented instead.
    pub(super) fn present_own(&mut self, device: &Device, frame: &Arc<GpuVideoFrame>) -> bool {
        let Some(renderer) = layer_renderer() else { return false };
        // (stage 18: the peak of the display the windows are on while Windows shows it in HDR, as the window last
        // read it: kompoz_platform::backend's)
        let peak = kompoz_platform::backend::display_peak().unwrap_or(0.0);
        let hdr = peak > 0.0 && frame.is_hdr();
        let (w, h) = (self.size.0.max(1), self.size.1.max(1));
        let scaled = self.shape((w, h), hdr);
        if self.own.as_ref().is_none_or(|o| o.shape != (w, h, hdr)) {
            self.own = OwnTarget::new(device, (w, h, hdr));
        }
        let Some(own) = self.own.as_ref().filter(|_| self.buffer == (w, h)) else { return false };
        let (video, encoding, format) = if hdr {
            let video = VideoTarget {
                hdr: true,
                sdr_white_nits: 203.0,
                peak_nits: peak.max(203.0),
                headroom: peak.max(203.0) / 203.0,
                wide_gamut: false,
            };
            (video, Some(HdrEncoding::ScRgb), GpuFormat::Rgba16f)
        } else {
            (VideoTarget::default(), None, GpuFormat::Bgra8)
        };
        let size = (w as i32, h as i32);
        // (filling the layer: it is the picture's shape, its content scale applied)
        let how = LayerDraw { rect: [0.0, 0.0, w as f32, h as f32], video, encoding };
        if !renderer.draw(frame, ExternalTarget::D3D11(own.handle.0 as usize), size, format, how) {
            return false;
        }
        // SAFETY: the renderer is done with the texture (it waited for its GPU); copied into the back buffer (held
        // only for the copy; of the texture's size) on the engine's device, then presented, the visual's new scale
        // committed with it.
        unsafe {
            let Ok(buffer) = self.swapchain.GetBuffer::<ID3D11Texture2D>(0) else { return false };
            device.context.CopyResource(&buffer, &own.texture);
            drop(buffer);
            if self.swapchain.Present(1, DXGI_PRESENT(0)).is_err() {
                return false;
            }
            if scaled {
                let _ = self.device.Commit();
            }
        }
        self.dirty = false;
        self.last_own = Some(frame.clone());
        true
    }
}
