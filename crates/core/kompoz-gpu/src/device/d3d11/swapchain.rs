//! The window's swapchain — DXGI's flip model (FLIP_DISCARD, two buffers: buffer 0 is always the one to draw into),
//! BGRA8, or for an HDR display HDR10 (10-bit, ST 2084 with BT.2020's primaries, told the content's metadata) or
//! scRGB (half floats, linear BT.709) — made again at the drawable's size; and (stage 17 V7) a [`FrameSink`]'s
//! targets while it shows the frames instead: its shared textures opened on the device (on the same adapter) or a
//! texture of the device's read back.
//!
//! [`FrameSink`]: crate::device::FrameSink

use super::D3D11Device;
use crate::device::{Format, HdrEncoding, HdrEncodings, IRect, TextureId, TextureUsage, log};
use kompoz_graphics::colorimetry::HdrMetadata;
use windows::Win32::Foundation::HWND;
use windows::Win32::Graphics::Direct3D11::ID3D11Texture2D;
use windows::Win32::Graphics::Dxgi::Common::{
    DXGI_ALPHA_MODE_IGNORE, DXGI_COLOR_SPACE_RGB_FULL_G10_NONE_P709, DXGI_COLOR_SPACE_RGB_FULL_G22_NONE_P709,
    DXGI_COLOR_SPACE_RGB_FULL_G2084_NONE_P2020, DXGI_COLOR_SPACE_TYPE, DXGI_FORMAT, DXGI_FORMAT_B8G8R8A8_UNORM,
    DXGI_FORMAT_R10G10B10A2_UNORM, DXGI_FORMAT_R16G16B16A16_FLOAT, DXGI_SAMPLE_DESC,
};
use windows::Win32::Graphics::Dxgi::{
    DXGI_HDR_METADATA_HDR10, DXGI_HDR_METADATA_TYPE_HDR10, DXGI_HDR_METADATA_TYPE_NONE, DXGI_MWA_NO_ALT_ENTER,
    DXGI_PRESENT, DXGI_SCALING_STRETCH, DXGI_SWAP_CHAIN_DESC1, DXGI_SWAP_CHAIN_FLAG, DXGI_SWAP_EFFECT_FLIP_DISCARD,
    DXGI_USAGE_RENDER_TARGET_OUTPUT, DXGI_USAGE_SHADER_INPUT, IDXGIAdapter, IDXGIDevice, IDXGIFactory2, IDXGIOutput6,
    IDXGISwapChain1, IDXGISwapChain3, IDXGISwapChain4,
};
use windows::core::Interface;

const BUFFERS: u32 = 2;

/// The window's swapchain and what it is now.
pub(super) struct Swapchain {
    chain: IDXGISwapChain1,
    /// The size its buffers are (0: to be made again).
    pub size: (i32, i32),
    /// Its buffer to draw into, in the device's table (while its size is current).
    pub texture: Option<TextureId>,
    pub hdr: Option<HdrEncoding>,
    hdr_wanted: Option<HdrEncoding>,
    hdr_metadata: Option<HdrMetadata>,
    /// Frames went to the sink since it last presented.
    _hwnd: isize,
}

impl Swapchain {
    pub fn format(&self) -> Format {
        swapchain_format(self.hdr)
    }
}

/// The swapchain's format for an encoding.
fn swapchain_format(hdr: Option<HdrEncoding>) -> Format {
    match hdr {
        Some(HdrEncoding::ScRgb) => Format::Rgba16f,
        Some(HdrEncoding::Pq) => Format::Rgb10a2,
        _ => Format::Bgra8,
    }
}

fn dxgi_format(hdr: Option<HdrEncoding>) -> DXGI_FORMAT {
    match hdr {
        Some(HdrEncoding::ScRgb) => DXGI_FORMAT_R16G16B16A16_FLOAT,
        Some(HdrEncoding::Pq) => DXGI_FORMAT_R10G10B10A2_UNORM,
        _ => DXGI_FORMAT_B8G8R8A8_UNORM,
    }
}

fn color_space(hdr: Option<HdrEncoding>) -> DXGI_COLOR_SPACE_TYPE {
    match hdr {
        Some(HdrEncoding::ScRgb) => DXGI_COLOR_SPACE_RGB_FULL_G10_NONE_P709,
        Some(HdrEncoding::Pq) => DXGI_COLOR_SPACE_RGB_FULL_G2084_NONE_P2020,
        _ => DXGI_COLOR_SPACE_RGB_FULL_G22_NONE_P709,
    }
}

/// HDR10's metadata as DXGI takes it (chromaticities in 0.00002s, the least luminance in 0.0001 cd/m²).
pub(super) fn hdr10_metadata(m: Option<HdrMetadata>) -> DXGI_HDR_METADATA_HDR10 {
    let m = m.unwrap_or(HdrMetadata {
        red: (0.708, 0.292),
        green: (0.170, 0.797),
        blue: (0.131, 0.046),
        white: (0.3127, 0.3290),
        max_mastering_luminance: 1000.0,
        min_mastering_luminance: 0.005,
        max_content_light_level: 1000.0,
        max_frame_average_light_level: 400.0,
    });
    let xy = |(x, y): (f32, f32)| [(x * 50000.0).round() as u16, (y * 50000.0).round() as u16];
    DXGI_HDR_METADATA_HDR10 {
        RedPrimary: xy(m.red),
        GreenPrimary: xy(m.green),
        BluePrimary: xy(m.blue),
        WhitePoint: xy(m.white),
        MaxMasteringLuminance: m.max_mastering_luminance.round() as u32,
        MinMasteringLuminance: (m.min_mastering_luminance * 10000.0).round() as u32,
        MaxContentLightLevel: m.max_content_light_level.round().clamp(0.0, 65535.0) as u16,
        MaxFrameAverageLightLevel: m.max_frame_average_light_level.round().clamp(0.0, 65535.0) as u16,
    }
}

/// The sink's targets and what was drawn into them.
#[derive(Default)]
pub(super) struct SinkTargets {
    pub targets: Vec<TextureId>,
    /// The targets are the sink's shared textures (else the device's own, read back).
    pub shared: bool,
    pub size: (i32, i32),
    pub index: usize,
    /// A target was handed out for this frame.
    pub acquired: bool,
    /// Frames went to the sink since the swapchain last presented.
    pub showing: bool,
}

impl D3D11Device {
    /// The window's swapchain (made at its size as the first frame is drawn).
    pub(super) fn make_swapchain(&mut self, hwnd: isize) -> Result<Swapchain, String> {
        let dxgi = self.device.cast::<IDXGIDevice>().map_err(|e| format!("Direct3D 11: {e}"))?;
        // SAFETY: the device's adapter and its factory, the window's swapchain made for this device.
        let chain = unsafe {
            let adapter: IDXGIAdapter = dxgi.GetAdapter().map_err(|e| format!("Direct3D 11: {e}"))?;
            let factory: IDXGIFactory2 = adapter.GetParent().map_err(|e| format!("DXGI 1.2: {e}"))?;
            let desc = DXGI_SWAP_CHAIN_DESC1 {
                Width: 0,
                Height: 0,
                Format: DXGI_FORMAT_B8G8R8A8_UNORM,
                Stereo: false.into(),
                SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
                BufferUsage: DXGI_USAGE_RENDER_TARGET_OUTPUT | DXGI_USAGE_SHADER_INPUT,
                BufferCount: BUFFERS,
                Scaling: DXGI_SCALING_STRETCH,
                SwapEffect: DXGI_SWAP_EFFECT_FLIP_DISCARD,
                AlphaMode: DXGI_ALPHA_MODE_IGNORE,
                Flags: 0,
            };
            let window = HWND(hwnd as *mut _);
            let chain = factory
                .CreateSwapChainForHwnd(&self.device, window, &desc, None, None)
                .map_err(|e| format!("Direct3D 11: no flip-model swapchain ({e})"))?;
            // (Alt+Enter is the app's: KompozR's full screen is a borderless window's.)
            let _ = factory.MakeWindowAssociation(window, DXGI_MWA_NO_ALT_ENTER);
            chain
        };
        Ok(Swapchain {
            chain,
            size: (0, 0),
            texture: None,
            hdr: None,
            hdr_wanted: None,
            hdr_metadata: None,
            _hwnd: hwnd,
        })
    }

    /// The buffer to draw into this frame: the swapchain's buffers made again first where the drawable's size or the
    /// HDR asked for changed.
    pub(super) fn acquire_backbuffer(&mut self) -> Option<TextureId> {
        let (w, h) = self.drawable_size.as_ref().map_or((0, 0), |size| size());
        let s = self.swapchain.as_ref()?;
        if w <= 0 || h <= 0 {
            return None;
        }
        if s.size == (w, h) && s.hdr == s.hdr_wanted && s.texture.is_some() {
            return s.texture;
        }
        // (The buffers' references let go of before they are made again.)
        if let Some(old) = self.swapchain.as_mut().and_then(|s| s.texture.take()) {
            self.textures.remove(old);
        }
        // SAFETY: the context let go of what it bound (the buffers among them).
        unsafe {
            self.context.OMSetRenderTargets(None, None);
            self.context.Flush();
        }
        let s = self.swapchain.as_mut()?;
        let hdr = s.hdr_wanted;
        let chain = s.chain.clone();
        // SAFETY: no reference to the buffers is left (the device's view gone, the context's unbound).
        let resized =
            unsafe { chain.ResizeBuffers(BUFFERS, w as u32, h as u32, dxgi_format(hdr), DXGI_SWAP_CHAIN_FLAG(0)) };
        if let Err(e) = resized {
            if !self.check_removed(e.code()) {
                log(&format!("kompoz: Direct3D 11: the swapchain's buffers couldn't be made {w}x{h} ({e})"));
            }
            return None;
        }
        let mut shown = hdr;
        if let Ok(chain3) = chain.cast::<IDXGISwapChain3>() {
            // SAFETY: a setting of the swapchain's buffers' color space, of those it supports.
            unsafe {
                let space = color_space(hdr);
                let supported = chain3.CheckColorSpaceSupport(space).unwrap_or(0) & 1 != 0;
                if supported {
                    let _ = chain3.SetColorSpace1(space);
                } else if hdr.is_some() {
                    log(&format!("kompoz: Direct3D 11: this display can't show {hdr:?}: SDR"));
                    shown = None;
                    let _ =
                        chain.ResizeBuffers(BUFFERS, w as u32, h as u32, dxgi_format(None), DXGI_SWAP_CHAIN_FLAG(0));
                    let _ = chain3.SetColorSpace1(color_space(None));
                }
            }
        }
        let s = self.swapchain.as_mut()?;
        s.size = (w, h);
        s.hdr = shown;
        if shown.is_none() {
            s.hdr_wanted = None;
        }
        self.tell_hdr_metadata();
        // SAFETY: buffer 0, the one drawn into (the flip model's), as a texture.
        let buffer: ID3D11Texture2D = match unsafe { chain.GetBuffer(0) } {
            Ok(b) => b,
            Err(e) => {
                self.check_removed(e.code());
                return None;
            }
        };
        let id = self.insert_texture(buffer, w, h, swapchain_format(shown), 1, true);
        self.swapchain.as_mut()?.texture = Some(id);
        Some(id)
    }

    /// The frame presented (waiting for the display's refresh).
    pub(super) fn present(&mut self) {
        let Some(s) = self.swapchain.as_ref() else {
            // SAFETY: submits what was recorded.
            unsafe { self.context.Flush() };
            return;
        };
        if s.texture.is_none() {
            // SAFETY: as above.
            unsafe { self.context.Flush() };
            return;
        }
        let chain = s.chain.clone();
        // SAFETY: the swapchain's buffer 0 was drawn into this frame.
        let hr = unsafe { chain.Present(1, DXGI_PRESENT(0)) };
        if hr.is_err() && !self.check_removed(hr) {
            log(&format!("kompoz: Direct3D 11: present failed ({:#x})", hr.0 as u32));
        }
        self.swapchain_shown();
    }

    /// The HDR encodings the window's display shows now (Windows' HDR on for it: HDR10 and scRGB).
    pub(super) fn output_hdr_encodings(&self) -> HdrEncodings {
        let Some(s) = self.swapchain.as_ref() else { return Vec::new() };
        // SAFETY: queries of the output the window is on now.
        let hdr = unsafe {
            s.chain
                .GetContainingOutput()
                .ok()
                .and_then(|o| o.cast::<IDXGIOutput6>().ok())
                .and_then(|o| o.GetDesc1().ok())
                .is_some_and(|d| d.ColorSpace == DXGI_COLOR_SPACE_RGB_FULL_G2084_NONE_P2020)
        };
        if hdr { vec![HdrEncoding::Pq, HdrEncoding::ScRgb] } else { Vec::new() }
    }

    pub(super) fn want_hdr(&mut self, encoding: Option<HdrEncoding>, metadata: Option<HdrMetadata>) -> bool {
        let offered = self.output_hdr_encodings();
        let Some(s) = self.swapchain.as_mut() else { return encoding.is_none() };
        if s.hdr_wanted != encoding && encoding.is_some_and(|e| !offered.contains(&e)) {
            return false;
        }
        let metadata_changed = s.hdr_metadata != metadata;
        s.hdr_metadata = metadata;
        if s.hdr_wanted != encoding {
            s.hdr_wanted = encoding;
        } else if metadata_changed {
            self.tell_hdr_metadata();
        }
        true
    }

    /// An HDR10 swapchain told the content's mastering display and light levels.
    fn tell_hdr_metadata(&self) {
        let Some(s) = self.swapchain.as_ref() else { return };
        let Ok(chain4) = s.chain.cast::<IDXGISwapChain4>() else { return };
        // SAFETY: the metadata's bytes, read during the call.
        unsafe {
            if s.hdr == Some(HdrEncoding::Pq) {
                let m = hdr10_metadata(s.hdr_metadata);
                let bytes =
                    std::slice::from_raw_parts((&m as *const DXGI_HDR_METADATA_HDR10).cast::<u8>(), size_of_val(&m));
                let _ = chain4.SetHDRMetaData(DXGI_HDR_METADATA_TYPE_HDR10, Some(bytes));
            } else {
                let _ = chain4.SetHDRMetaData(DXGI_HDR_METADATA_TYPE_NONE, None);
            }
        }
    }

    // ---- The sink's ----

    /// Whether frames go to the sink now.
    pub(super) fn sinking(&mut self) -> bool {
        self.sink.as_mut().is_some_and(|s| s.active())
    }

    /// The target this frame is drawn into (made again at the drawable's size).
    pub(super) fn acquire_sink(&mut self) -> Option<TextureId> {
        if self.sink_targets.acquired {
            return self.sink_targets.targets.get(self.sink_targets.index).copied();
        }
        let (w, h) = self.drawable_size.as_ref().map_or((0, 0), |size| size());
        if w <= 0 || h <= 0 {
            return None;
        }
        if self.sink_targets.size != (w, h) || self.sink_targets.targets.is_empty() {
            self.make_sink_targets(w, h);
        }
        let s = &mut self.sink_targets;
        if s.targets.is_empty() {
            return None;
        }
        s.index = (s.index + 1) % s.targets.len();
        s.acquired = true;
        Some(s.targets[s.index])
    }

    fn destroy_sink_targets(&mut self) {
        self.wait_for_gpu();
        for id in std::mem::take(&mut self.sink_targets.targets) {
            self.textures.remove(id);
        }
        self.sink_targets.size = (0, 0);
        self.sink_targets.shared = false;
    }

    /// Targets for frames `w` × `h`: the sink's shared textures opened on the device, else one of its own.
    fn make_sink_targets(&mut self, w: i32, h: i32) {
        self.destroy_sink_targets();
        self.sink_targets.size = (w, h);
        let luid = Some(self.adapter.luid);
        let handles = self.sink.as_mut().map(|s| s.shared_targets(luid, w, h, true)).unwrap_or_default();
        let mut opened = Vec::new();
        for &handle in &handles {
            match self.open_shared(handle, w, h, Format::Bgra8, true) {
                Some(id) => opened.push(id),
                None => break,
            }
        }
        if !handles.is_empty() && opened.len() == handles.len() {
            self.sink_targets.targets = opened;
            self.sink_targets.shared = true;
            return;
        }
        for id in opened {
            self.textures.remove(id);
        }
        if !handles.is_empty() {
            log("kompoz: GPU: the window's shared textures can't be drawn into: its frames read back");
            if let Some(s) = self.sink.as_mut() {
                s.shared_targets(None, w, h, true);
            }
        }
        if let Some(id) = self.make_texture(w, h, Format::Bgra8, TextureUsage::RENDER_TARGET | TextureUsage::SAMPLED) {
            self.sink_targets.targets.push(id);
        }
    }

    /// The frame drawn into the sink's target: submitted, the GPU waited for, and handed to the sink — a shared
    /// texture's index, or its pixels read back.
    pub(super) fn end_sink_frame(&mut self, present: bool) {
        self.sink_targets.acquired = false;
        let index = self.sink_targets.index;
        let Some(&id) = self.sink_targets.targets.get(index) else { return };
        if !present {
            // SAFETY: submits what was recorded.
            unsafe { self.context.Flush() };
            return;
        }
        let pixels = if self.sink_targets.shared {
            self.wait_for_gpu();
            None
        } else {
            Some(self.read_texels(id, IRect::new(0, 0, id.width(), id.height())))
        };
        self.sink_targets.showing = true;
        if let Some(sink) = self.sink.as_mut() {
            match pixels {
                Some(pixels) => sink.show_pixels(id.width(), id.height(), &pixels),
                None => sink.show_shared(index),
            }
        }
    }

    /// The swapchain presented again: the sink lets go of what it showed.
    fn swapchain_shown(&mut self) {
        if std::mem::take(&mut self.sink_targets.showing)
            && let Some(sink) = self.sink.as_mut()
        {
            sink.swapchain_presented();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hdr10_metadata_is_dxgis() {
        let m = hdr10_metadata(None);
        assert_eq!(m.WhitePoint, [15635, 16450]);
        assert_eq!((m.MaxMasteringLuminance, m.MinMasteringLuminance), (1000, 50));
        assert_eq!(swapchain_format(Some(HdrEncoding::Pq)), Format::Rgb10a2);
        assert_eq!(dxgi_format(Some(HdrEncoding::ScRgb)), DXGI_FORMAT_R16G16B16A16_FLOAT);
    }
}
