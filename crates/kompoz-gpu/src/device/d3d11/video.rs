//! Other APIs' textures on the device, through their NT handles (`D3D11_RESOURCE_MISC_SHARED_NTHANDLE`,
//! `OpenSharedResource1`): video frames a decoder made (Media Foundation's: NV12, P010, BGRA8, …; a plane each a
//! view in its own format — R8 / R8G8, R16 / R16G16 — of the one texture, sampled as the Vulkan backend samples its
//! planes), kept by their decoders' buffers while those keep coming; and targets drawn into (a native video layer's,
//! a [`FrameSink`](crate::device::FrameSink)'s).

use super::D3D11Device;
use super::texture::DxTexture;
use crate::device::{Format, TextureId, log};
use kompoz_graphics::external::{ExternalBuffer as VideoBuffer, ExternalImage, PlanarFormat as VideoPixelFormat};
use windows::Win32::Foundation::HANDLE;
use windows::Win32::Graphics::Direct3D11::{ID3D11Device1, ID3D11Texture2D};
use windows::Win32::Graphics::Dxgi::Common::{
    DXGI_FORMAT, DXGI_FORMAT_B8G8R8A8_UNORM, DXGI_FORMAT_R8_UNORM, DXGI_FORMAT_R8G8_UNORM, DXGI_FORMAT_R8G8B8A8_UNORM,
    DXGI_FORMAT_R10G10B10A2_UNORM, DXGI_FORMAT_R16_UNORM, DXGI_FORMAT_R16G16_UNORM, DXGI_FORMAT_R16G16B16A16_FLOAT,
};
use windows::core::Interface;

/// Imports not used for this many frames are let go of (a decoder's pool that went).
const STALE_FRAMES: u64 = 120;

/// A decoder's buffer opened: its planes (as textures), its shape, and when it was last used.
pub(super) struct Imported {
    planes: Vec<TextureId>,
    shape: (VideoPixelFormat, i32, i32),
    used: u64,
}

/// A frame's planes: each one's view format and the texture format it is sampled as.
fn plane_formats(format: VideoPixelFormat) -> Option<&'static [(DXGI_FORMAT, Format)]> {
    Some(match format {
        VideoPixelFormat::Nv12 => &[(DXGI_FORMAT_R8_UNORM, Format::R8), (DXGI_FORMAT_R8G8_UNORM, Format::Rg8)],
        VideoPixelFormat::P010 | VideoPixelFormat::P012 | VideoPixelFormat::P016 => {
            &[(DXGI_FORMAT_R16_UNORM, Format::R16), (DXGI_FORMAT_R16G16_UNORM, Format::Rg16)]
        }
        VideoPixelFormat::Bgra8 => &[(DXGI_FORMAT_B8G8R8A8_UNORM, Format::Bgra8)],
        VideoPixelFormat::Rgba8 => &[(DXGI_FORMAT_R8G8B8A8_UNORM, Format::Rgba8)],
        VideoPixelFormat::Rgb10a2 => &[(DXGI_FORMAT_R10G10B10A2_UNORM, Format::Rgb10a2)],
        VideoPixelFormat::Rgba16f => &[(DXGI_FORMAT_R16G16B16A16_FLOAT, Format::Rgba16f)],
        // (Three planes are no Direct3D texture's; software decoders' layouts are uploaded, not imported.)
        _ => return None,
    })
}

impl D3D11Device {
    /// A texture another API shares by its NT handle, opened on the device.
    fn open_texture(&mut self, handle: usize) -> Option<ID3D11Texture2D> {
        let device1 = self.device.cast::<ID3D11Device1>().ok()?;
        // SAFETY: the handle is an NT handle of a shared texture, open while its owner (a frame, a sink) lives.
        match unsafe { device1.OpenSharedResource1::<ID3D11Texture2D>(HANDLE(handle as *mut _)) } {
            Ok(t) => Some(t),
            Err(e) => {
                if !self.check_removed(e.code()) {
                    log(&format!("kompoz: Direct3D 11: a shared texture can't be opened ({e})"));
                }
                None
            }
        }
    }

    /// A shared texture opened as a texture of the device's (a render target where `target`).
    pub(super) fn open_shared(
        &mut self,
        handle: usize,
        width: i32,
        height: i32,
        format: Format,
        target: bool,
    ) -> Option<TextureId> {
        let texture = self.open_texture(handle)?;
        Some(self.insert_texture(texture, width, height, format, 1, target))
    }

    /// (stage 18) Another API's target (its NT handle), drawn into.
    pub(super) fn open_target(&mut self, handle: usize, width: i32, height: i32, format: Format) -> Option<TextureId> {
        let id = self.open_shared(handle, width, height, format, true)?;
        if self.textures.get(id).is_some_and(|t| t.rtv.is_none()) {
            self.textures.remove(id);
            log("kompoz: Direct3D 11: a shared target isn't a render target");
            return None;
        }
        self.targets.push(id);
        Some(id)
    }

    /// A video frame's planes as textures: a shared Direct3D 11 texture opened (once for each of its decoder's
    /// buffers, kept while those keep coming).
    pub(super) fn import_frame(&mut self, frame: &ExternalImage<'_>) -> Option<Vec<TextureId>> {
        let VideoBuffer::D3D11Texture { handle } = &frame.buffer else { return None };
        let key = frame.buffer_id.unwrap_or(handle.0 as u64);
        let shape = (frame.format, frame.width, frame.height);
        if let Some(e) = self.imports.get_mut(&key) {
            if e.shape == shape {
                e.used = self.frame_count;
                return Some(e.planes.clone());
            }
            self.drop_import(key);
        }
        let formats = plane_formats(frame.format)?;
        let texture = self.open_texture(handle.0)?;
        let mut planes = Vec::new();
        for (i, &(view_format, format)) in formats.iter().enumerate() {
            let (w, h) = frame.format.plane_size(i, frame.width, frame.height);
            let Some(srv) = self.shader_view(&texture, view_format, 1) else {
                log(&format!(
                    "kompoz: video: a shared Direct3D 11 {:?} texture's plane {i} can't be sampled here",
                    frame.format
                ));
                for p in planes {
                    self.textures.remove(p);
                }
                return None;
            };
            let plane = DxTexture { texture: texture.clone(), srv: Some(srv), rtv: None, levels: 1, discarded: false };
            planes.push(self.textures.insert(plane, w, h, format));
        }
        self.imports.insert(key, Imported { planes: planes.clone(), shape, used: self.frame_count });
        Some(planes)
    }

    fn drop_import(&mut self, key: u64) {
        if let Some(e) = self.imports.remove(&key) {
            for p in e.planes {
                self.textures.remove(p);
            }
        }
    }

    /// Imports not used for a while let go of.
    pub(super) fn age_imports(&mut self) {
        let now = self.frame_count;
        let stale: Vec<u64> =
            self.imports.iter().filter(|(_, e)| now.saturating_sub(e.used) > STALE_FRAMES).map(|(k, _)| *k).collect();
        for key in stale {
            self.drop_import(key);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn planes_are_viewed_as_vulkan_samples_them() {
        assert_eq!(plane_formats(VideoPixelFormat::Nv12).unwrap()[1].1, Format::Rg8);
        assert_eq!(plane_formats(VideoPixelFormat::P010).unwrap()[0].0, DXGI_FORMAT_R16_UNORM);
        assert!(plane_formats(VideoPixelFormat::I420).is_none());
    }
}
