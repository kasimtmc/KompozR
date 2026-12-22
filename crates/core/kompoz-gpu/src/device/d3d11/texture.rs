//! Textures: the device's table of them (ids with generations, as the other backends'), their views, and what the
//! immediate context does with them outside passes: uploads (`UpdateSubresource`), copies, mipmaps
//! (`GenerateMips`), readbacks through a staging texture.

use super::D3D11Device;
use crate::device::{Format, IRect, TextureId, TextureUsage};
use windows::Win32::Graphics::Direct3D::D3D11_SRV_DIMENSION_TEXTURE2D;
use windows::Win32::Graphics::Direct3D11::{
    D3D11_BIND_FLAG, D3D11_BIND_RENDER_TARGET, D3D11_BIND_SHADER_RESOURCE, D3D11_BOX, D3D11_CPU_ACCESS_READ,
    D3D11_MAP_READ, D3D11_MAPPED_SUBRESOURCE, D3D11_RESOURCE_MISC_FLAG, D3D11_RESOURCE_MISC_GENERATE_MIPS,
    D3D11_SHADER_RESOURCE_VIEW_DESC, D3D11_SHADER_RESOURCE_VIEW_DESC_0, D3D11_TEX2D_SRV, D3D11_TEXTURE2D_DESC,
    D3D11_USAGE_DEFAULT, D3D11_USAGE_STAGING, ID3D11RenderTargetView, ID3D11ShaderResourceView, ID3D11Texture2D,
};
use windows::Win32::Graphics::Dxgi::Common::{
    DXGI_FORMAT, DXGI_FORMAT_B8G8R8A8_UNORM, DXGI_FORMAT_R8_UNORM, DXGI_FORMAT_R8G8_UNORM, DXGI_FORMAT_R8G8B8A8_UNORM,
    DXGI_FORMAT_R10G10B10A2_UNORM, DXGI_FORMAT_R16_FLOAT, DXGI_FORMAT_R16_UNORM, DXGI_FORMAT_R16G16_UNORM,
    DXGI_FORMAT_R16G16B16A16_FLOAT, DXGI_FORMAT_R32G32B32A32_FLOAT, DXGI_SAMPLE_DESC,
};

/// DXGI's format of a texture's.
pub(super) fn dx_format(format: Format) -> DXGI_FORMAT {
    match format {
        Format::Rgba8 => DXGI_FORMAT_R8G8B8A8_UNORM,
        Format::Bgra8 => DXGI_FORMAT_B8G8R8A8_UNORM,
        Format::R16f => DXGI_FORMAT_R16_FLOAT,
        Format::Rgba32f => DXGI_FORMAT_R32G32B32A32_FLOAT,
        Format::Rgba16f => DXGI_FORMAT_R16G16B16A16_FLOAT,
        Format::R8 => DXGI_FORMAT_R8_UNORM,
        Format::Rg8 => DXGI_FORMAT_R8G8_UNORM,
        Format::R16 => DXGI_FORMAT_R16_UNORM,
        Format::Rg16 => DXGI_FORMAT_R16G16_UNORM,
        Format::Rgb10a2 => DXGI_FORMAT_R10G10B10A2_UNORM,
    }
}

/// A texture of the device's: the resource, its views (what it is made for), its levels.
pub(super) struct DxTexture {
    pub texture: ID3D11Texture2D,
    pub srv: Option<ID3D11ShaderResourceView>,
    pub rtv: Option<ID3D11RenderTargetView>,
    pub levels: u32,
    /// Its next pass that doesn't clear needn't load it.
    pub discarded: bool,
}

/// The textures by slot, each slot's generation telling ids of textures gone from those of the one there.
#[derive(Default)]
pub(super) struct Textures {
    slots: Vec<(u32, Option<DxTexture>)>,
    free: Vec<u32>,
}

impl Textures {
    pub fn insert(&mut self, texture: DxTexture, width: i32, height: i32, format: Format) -> TextureId {
        let slot = self.free.pop().unwrap_or_else(|| {
            self.slots.push((0, None));
            self.slots.len() as u32 - 1
        });
        let entry = &mut self.slots[slot as usize];
        entry.1 = Some(texture);
        TextureId::new(slot, entry.0, width, height, format)
    }

    pub fn remove(&mut self, id: TextureId) -> Option<DxTexture> {
        let entry = self.slots.get_mut(id.slot() as usize).filter(|(g, t)| *g == id.generation() && t.is_some())?;
        entry.0 = entry.0.wrapping_add(1);
        self.free.push(id.slot());
        entry.1.take()
    }

    pub fn get(&self, id: TextureId) -> Option<&DxTexture> {
        match self.slots.get(id.slot() as usize) {
            Some((generation, Some(t))) if *generation == id.generation() => Some(t),
            _ => None,
        }
    }

    pub fn get_mut(&mut self, id: TextureId) -> Option<&mut DxTexture> {
        match self.slots.get_mut(id.slot() as usize) {
            Some((generation, Some(t))) if *generation == id.generation() => Some(t),
            _ => None,
        }
    }

    /// Every texture let go of (the device going, or lost).
    pub fn clear(&mut self) {
        for (generation, texture) in &mut self.slots {
            if texture.take().is_some() {
                *generation = generation.wrapping_add(1);
            }
        }
        self.free = (0..self.slots.len() as u32).rev().collect();
    }
}

/// Whether `region` is within the texture.
fn within(region: IRect, id: TextureId) -> bool {
    region.x >= 0 && region.y >= 0 && region.x + region.width <= id.width() && region.y + region.height <= id.height()
}

/// A box of a region (one slice).
fn region_box(r: IRect) -> D3D11_BOX {
    D3D11_BOX {
        left: r.x as u32,
        top: r.y as u32,
        front: 0,
        right: (r.x + r.width) as u32,
        bottom: (r.y + r.height) as u32,
        back: 1,
    }
}

/// How many levels a mipmapped texture of this size has (down to a texel).
fn mip_levels(width: i32, height: i32) -> u32 {
    32 - (width.max(height).max(1) as u32).leading_zeros()
}

impl D3D11Device {
    /// A shader resource view of `texture`'s plane in `format` (its first `levels` levels).
    pub(super) fn shader_view(
        &self,
        texture: &ID3D11Texture2D,
        format: DXGI_FORMAT,
        levels: u32,
    ) -> Option<ID3D11ShaderResourceView> {
        let desc = D3D11_SHADER_RESOURCE_VIEW_DESC {
            Format: format,
            ViewDimension: D3D11_SRV_DIMENSION_TEXTURE2D,
            Anonymous: D3D11_SHADER_RESOURCE_VIEW_DESC_0 {
                Texture2D: D3D11_TEX2D_SRV { MostDetailedMip: 0, MipLevels: levels },
            },
        };
        let mut view = None;
        // SAFETY: a valid view of the texture's levels in a format of its (or of its plane's).
        unsafe { self.device.CreateShaderResourceView(texture, Some(&desc), Some(&mut view)) }.ok()?;
        view
    }

    pub(super) fn make_texture(
        &mut self,
        width: i32,
        height: i32,
        format: Format,
        usage: TextureUsage,
    ) -> Option<TextureId> {
        if width <= 0 || height <= 0 || width > self.max_dimension || height > self.max_dimension {
            return None;
        }
        let mipmapped = usage.contains(TextureUsage::MIPMAPPED);
        let target = usage.contains(TextureUsage::RENDER_TARGET) || mipmapped;
        let levels = if mipmapped { mip_levels(width, height) } else { 1 };
        let mut bind = D3D11_BIND_SHADER_RESOURCE.0;
        if target {
            bind |= D3D11_BIND_RENDER_TARGET.0;
        }
        let desc = D3D11_TEXTURE2D_DESC {
            Width: width as u32,
            Height: height as u32,
            MipLevels: levels,
            ArraySize: 1,
            Format: dx_format(format),
            SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
            Usage: D3D11_USAGE_DEFAULT,
            BindFlags: D3D11_BIND_FLAG(bind).0 as u32,
            CPUAccessFlags: 0,
            MiscFlags: if mipmapped { D3D11_RESOURCE_MISC_GENERATE_MIPS.0 as u32 } else { 0 },
        };
        let mut texture = None;
        // SAFETY: a valid 2D texture's description (a positive size within the device's, a format of the table).
        if let Err(e) = unsafe { self.device.CreateTexture2D(&desc, None, Some(&mut texture)) } {
            self.check_removed(e.code());
            return None;
        }
        let texture = texture?;
        Some(self.insert_texture(texture, width, height, format, levels, target))
    }

    /// A texture of the device's (made here, or another API's opened) in the table, with the views it is made for.
    pub(super) fn insert_texture(
        &mut self,
        texture: ID3D11Texture2D,
        width: i32,
        height: i32,
        format: Format,
        levels: u32,
        target: bool,
    ) -> TextureId {
        let mut desc = D3D11_TEXTURE2D_DESC::default();
        // SAFETY: a query of the texture.
        unsafe { texture.GetDesc(&mut desc) };
        let srv = if desc.BindFlags & D3D11_BIND_SHADER_RESOURCE.0 as u32 != 0 {
            self.shader_view(&texture, dx_format(format), levels)
        } else {
            None
        };
        let rtv = if target && desc.BindFlags & D3D11_BIND_RENDER_TARGET.0 as u32 != 0 {
            let mut view = None;
            // SAFETY: a render target view of the texture's first level in its own format.
            let _ = unsafe { self.device.CreateRenderTargetView(&texture, None, Some(&mut view)) };
            view
        } else {
            None
        };
        self.textures.insert(DxTexture { texture, srv, rtv, levels, discarded: false }, width, height, format)
    }

    pub(super) fn upload_texels(&mut self, id: TextureId, region: IRect, pixels: &[u8], row_bytes: usize) {
        assert!(within(region, id), "upload: {region:?} isn't within {id:?}");
        if region.is_empty() {
            return;
        }
        let Some(texture) = self.textures.get(id).map(|t| t.texture.clone()) else { return };
        let row = region.width as usize * id.format().bytes_per_texel();
        let rows = region.height as usize;
        assert!(row_bytes >= row && pixels.len() >= row_bytes * (rows - 1) + row, "upload: too few pixels");
        // (A `Bgra8` texture's given as RGBA, as every backend takes them: swapped into its order here.)
        let swapped: Vec<u8>;
        let (data, pitch) = if id.format() == Format::Bgra8 {
            let mut out = vec![0u8; row * rows];
            for (y, o) in out.chunks_exact_mut(row).enumerate() {
                let s = &pixels[y * row_bytes..y * row_bytes + row];
                for (o, s) in o.as_chunks_mut::<4>().0.iter_mut().zip(s.as_chunks::<4>().0) {
                    *o = [s[2], s[1], s[0], s[3]];
                }
            }
            swapped = out;
            (swapped.as_slice(), row)
        } else {
            (pixels, row_bytes)
        };
        let b = region_box(region);
        self.time_next(String::new);
        // SAFETY: the box is within the texture's first level; the data holds its rows `pitch` apart.
        unsafe { self.context.UpdateSubresource(&texture, 0, Some(&b), data.as_ptr().cast(), pitch as u32, 0) };
        self.time_done();
    }

    pub(super) fn make_mipmaps(&mut self, id: TextureId) {
        let Some(t) = self.textures.get(id) else { return };
        if t.levels <= 1 {
            return;
        }
        let Some(srv) = t.srv.clone() else { return };
        self.time_next(|| format!("mipmaps {}x{}", id.width(), id.height()));
        // SAFETY: a view of all of a texture made with GENERATE_MIPS, outside passes.
        unsafe { self.context.GenerateMips(&srv) };
        self.time_done();
    }

    pub(super) fn copy_texels(&mut self, source: TextureId, region: IRect, destination: TextureId, x: i32, y: i32) {
        assert!(within(region, source), "copy_texture: {region:?} isn't within {source:?}");
        assert!(
            within(IRect::new(x, y, region.width, region.height), destination),
            "copy_texture: the copy isn't within {destination:?}"
        );
        assert_eq!(source.format(), destination.format(), "copy_texture: textures of different formats");
        let (Some(from), Some(to)) = (self.textures.get(source), self.textures.get(destination)) else { return };
        if region.is_empty() {
            return;
        }
        let (from, to) = (from.texture.clone(), to.texture.clone());
        self.time_next(|| format!("copy {}x{}", region.width, region.height));
        let b = region_box(region);
        // SAFETY: both regions are within their textures' first levels, of the same format.
        unsafe { self.context.CopySubresourceRegion(&to, 0, x as u32, y as u32, 0, &from, 0, Some(&b)) };
        self.time_done();
    }

    /// The texels copied into a staging texture and mapped (the immediate context waits for the GPU).
    pub(super) fn read_texels(&mut self, id: TextureId, region: IRect) -> Vec<u8> {
        assert!(within(region, id), "read_pixels: {region:?} isn't within {id:?}");
        if region.is_empty() {
            return Vec::new();
        }
        let Some(texture) = self.textures.get(id).map(|t| t.texture.clone()) else { return Vec::new() };
        let mut desc = D3D11_TEXTURE2D_DESC::default();
        // SAFETY: a query of the texture.
        unsafe { texture.GetDesc(&mut desc) };
        let staging_desc = D3D11_TEXTURE2D_DESC {
            Width: region.width as u32,
            Height: region.height as u32,
            MipLevels: 1,
            ArraySize: 1,
            Format: desc.Format,
            SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
            Usage: D3D11_USAGE_STAGING,
            BindFlags: 0,
            CPUAccessFlags: D3D11_CPU_ACCESS_READ.0 as u32,
            MiscFlags: D3D11_RESOURCE_MISC_FLAG(0).0 as u32,
        };
        let mut staging: Option<ID3D11Texture2D> = None;
        // SAFETY: a staging texture of the region's size in the texture's format.
        if let Err(e) = unsafe { self.device.CreateTexture2D(&staging_desc, None, Some(&mut staging)) } {
            self.check_removed(e.code());
            return Vec::new();
        }
        let Some(staging) = staging else { return Vec::new() };
        let b = region_box(region);
        let row = region.width as usize * id.format().bytes_per_texel();
        let mut out = vec![0u8; row * region.height as usize];
        let mut mapped = D3D11_MAPPED_SUBRESOURCE::default();
        // SAFETY: the region is within the texture's first level; the staging texture is its size; mapped for
        // reading (waiting for the copy), its rows `RowPitch` apart, unmapped before it goes.
        unsafe {
            self.context.CopySubresourceRegion(&staging, 0, 0, 0, 0, &texture, 0, Some(&b));
            if let Err(e) = self.context.Map(&staging, 0, D3D11_MAP_READ, 0, Some(&mut mapped)) {
                self.check_removed(e.code());
                return Vec::new();
            }
            for (y, o) in out.chunks_exact_mut(row).enumerate() {
                let from = (mapped.pData as *const u8).add(y * mapped.RowPitch as usize);
                std::ptr::copy_nonoverlapping(from, o.as_mut_ptr(), row);
            }
            self.context.Unmap(&staging, 0);
        }
        if id.format() == Format::Bgra8 {
            for texel in out.as_chunks_mut::<4>().0 {
                texel.swap(0, 2);
            }
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mipmaps_go_down_to_a_texel() {
        assert_eq!(mip_levels(1, 1), 1);
        assert_eq!(mip_levels(256, 4), 9);
        assert_eq!(mip_levels(255, 300), 9);
        assert_eq!(dx_format(Format::Bgra8), DXGI_FORMAT_B8G8R8A8_UNORM);
    }
}
