//! Passes: a render target bound (cleared all of it, or an area of it by a draw), the viewport its size, scissors
//! kept within its area, uniforms (constant buffer 0, both stages), textures with their samplers (register i), and
//! instanced draws.

use super::D3D11Device;
use super::pipeline::{DxPipeline, blend_desc};
use crate::device::{
    BlendState, BufferRef, ClearColor, Filter, IRect, MAX_TEXTURES, MAX_UNIFORMS, PipelineId, Sampler, TextureId, Wrap,
    log,
};
use windows::Win32::Foundation::RECT;
use windows::Win32::Graphics::Direct3D::D3D11_PRIMITIVE_TOPOLOGY_TRIANGLELIST;
use windows::Win32::Graphics::Direct3D11::{
    D3D11_COMPARISON_NEVER, D3D11_FILTER_MIN_MAG_LINEAR_MIP_POINT, D3D11_FILTER_MIN_MAG_MIP_POINT, D3D11_FLOAT32_MAX,
    D3D11_MAP_WRITE_DISCARD, D3D11_MAPPED_SUBRESOURCE, D3D11_SAMPLER_DESC, D3D11_TEXTURE_ADDRESS_CLAMP,
    D3D11_TEXTURE_ADDRESS_MIRROR, D3D11_TEXTURE_ADDRESS_MODE, D3D11_TEXTURE_ADDRESS_WRAP, D3D11_VIEWPORT, ID3D11Buffer,
    ID3D11RenderTargetView, ID3D11SamplerState, ID3D11ShaderResourceView,
};

/// The pipeline clearing part of a target: a triangle over all of it, the color its uniforms (blending off).
const CLEAR_HLSL: &str = "cbuffer uniforms : register(b0) { float4 color; };
float4 vs(uint id : SV_VertexID) : SV_Position {
    float2 p = float2((id << 1) & 2, id & 2);
    return float4(p * 2.0 - 1.0, 0.0, 1.0);
}
float4 ps() : SV_Target { return color; }
";

fn dx_wrap(wrap: Wrap) -> D3D11_TEXTURE_ADDRESS_MODE {
    match wrap {
        Wrap::Clamp => D3D11_TEXTURE_ADDRESS_CLAMP,
        Wrap::Repeat => D3D11_TEXTURE_ADDRESS_WRAP,
        Wrap::Mirror => D3D11_TEXTURE_ADDRESS_MIRROR,
    }
}

/// The part of `a` within `b`.
pub(super) fn intersect(a: IRect, b: IRect) -> IRect {
    let (x0, y0) = (a.x.max(b.x), a.y.max(b.y));
    let (x1, y1) = ((a.x + a.width).min(b.x + b.width), (a.y + a.height).min(b.y + b.height));
    IRect::new(x0, y0, (x1 - x0).max(0), (y1 - y0).max(0))
}

impl D3D11Device {
    pub(super) fn start_pass(&mut self, target: TextureId, clear: Option<ClearColor>, area: Option<IRect>) {
        if self.target.is_some() {
            self.finish_pass();
        }
        let label = if self.is_window_target(target) {
            "window".to_string()
        } else {
            crate::device::pass_label(target.width(), target.height(), target.format(), false)
        };
        self.time_next(|| label);
        let bounds = target.bounds();
        let pass_area = intersect(area.unwrap_or(bounds), bounds);
        let whole = pass_area == bounds;
        let Some(t) = self.textures.get_mut(target) else {
            panic!("Device::begin_pass: {target:?} isn't the device's (or is gone)");
        };
        t.discarded = false;
        let Some(rtv) = t.rtv.clone() else {
            panic!("Device::begin_pass: {target:?} isn't a render target");
        };
        let viewport = D3D11_VIEWPORT {
            TopLeftX: 0.0,
            TopLeftY: 0.0,
            Width: target.width() as f32,
            Height: target.height() as f32,
            MinDepth: 0.0,
            MaxDepth: 1.0,
        };
        // SAFETY: the context's state set on the device's thread: no texture read while it is the target (the reads
        // unbound first), the view the target's, a viewport of its size.
        unsafe {
            self.context.PSSetShaderResources(0, Some(&[const { None::<ID3D11ShaderResourceView> }; MAX_TEXTURES]));
            self.context.OMSetRenderTargets(Some(&[Some(rtv.clone())]), None);
            self.context.RSSetViewports(Some(&[viewport]));
            self.context.RSSetState(&self.rasterizer);
            self.context.IASetPrimitiveTopology(D3D11_PRIMITIVE_TOPOLOGY_TRIANGLELIST);
            let uniforms = [Some(self.uniforms.clone())];
            self.context.VSSetConstantBuffers(0, Some(&uniforms));
            self.context.PSSetConstantBuffers(0, Some(&uniforms));
        }
        self.target = Some(target);
        self.pipeline = None;
        self.bound = [(None, Sampler::default()); MAX_TEXTURES];
        self.pass_area = pass_area;
        if let Some(c) = clear {
            if whole {
                // SAFETY: the target's view.
                unsafe { self.context.ClearRenderTargetView(&rtv, &[c.r, c.g, c.b, c.a]) };
            } else if !pass_area.is_empty() {
                self.clear_area(&rtv, pass_area, c);
            }
        }
        self.set_pass_scissor(pass_area);
    }

    /// Whether `target` is what the window shows (its back buffer, or the sink's target).
    fn is_window_target(&self, target: TextureId) -> bool {
        self.swapchain.as_ref().is_some_and(|s| s.texture == Some(target))
            || self.sink_targets.targets.contains(&target)
    }

    /// `area` of the target cleared to `c` by a draw (a clear is all of a view: ClearView, which takes rectangles,
    /// is Direct3D 11.1's and optional on 11_0's hardware).
    fn clear_area(&mut self, rtv: &ID3D11RenderTargetView, area: IRect, c: ClearColor) {
        let _ = rtv;
        if self.clear.is_none() {
            let shaders = &self.maker.shaders;
            let (Some(vs), Some(ps)) =
                (shaders.compile(CLEAR_HLSL, "vs", "vs_5_0", &[]), shaders.compile(CLEAR_HLSL, "ps", "ps_5_0", &[]))
            else {
                log("kompoz: Direct3D 11: the clear pipeline didn't compile");
                return;
            };
            let (mut vertex, mut pixel, mut blend) = (None, None, None);
            // SAFETY: bytecode the compiler made for these stages; the objects written ours.
            unsafe {
                let _ = self.device.CreateVertexShader(&vs, None, Some(&mut vertex));
                let _ = self.device.CreatePixelShader(&ps, None, Some(&mut pixel));
                let _ = self.device.CreateBlendState(&blend_desc(&BlendState::OFF), Some(&mut blend));
            }
            let (Some(vertex), Some(pixel), Some(blend)) = (vertex, pixel, blend) else { return };
            self.clear = Some(DxPipeline { vertex, pixel, layout: None, blend, stride: 0 });
        }
        let Some(clear) = &self.clear else { return };
        let (vertex, pixel, blend) = (clear.vertex.clone(), clear.pixel.clone(), clear.blend.clone());
        self.write_uniforms(&bytemuck_color(c));
        let rect = RECT { left: area.x, top: area.y, right: area.x + area.width, bottom: area.y + area.height };
        // SAFETY: the clear's shaders and state, a scissor within the target, one triangle.
        unsafe {
            self.context.VSSetShader(&vertex, None);
            self.context.PSSetShader(&pixel, None);
            self.context.IASetInputLayout(None);
            self.context.OMSetBlendState(&blend, None, u32::MAX);
            self.context.RSSetScissorRects(Some(&[rect]));
            self.context.Draw(3, 0);
        }
    }

    pub(super) fn set_pass_scissor(&mut self, rect: IRect) {
        let target = self.target.expect("a pass begun");
        let r = intersect(intersect(rect, self.pass_area), target.bounds());
        self.scissor_empty = r.is_empty();
        if !self.scissor_empty {
            let rect = RECT { left: r.x, top: r.y, right: r.x + r.width, bottom: r.y + r.height };
            // SAFETY: a scissor within the target.
            unsafe { self.context.RSSetScissorRects(Some(&[rect])) };
        }
    }

    pub(super) fn bind_pipeline(&mut self, id: PipelineId) {
        let Some(p) = self.pipeline(id) else { return };
        // SAFETY: the pipeline's objects, the device's.
        unsafe {
            self.context.VSSetShader(&p.vertex, None);
            self.context.PSSetShader(&p.pixel, None);
            self.context.IASetInputLayout(p.layout.as_ref());
            self.context.OMSetBlendState(&p.blend, None, u32::MAX);
        }
        self.pipeline = Some(p);
    }

    /// The uniforms' buffer written (its earlier contents the GPU's to keep: DISCARD).
    fn write_uniforms(&mut self, data: &[u8]) {
        let data = &data[..data.len().min(MAX_UNIFORMS)];
        let buffer: ID3D11Buffer = self.uniforms.clone();
        let mut mapped = D3D11_MAPPED_SUBRESOURCE::default();
        // SAFETY: a dynamic constant buffer of 128 bytes mapped for writing (at most that many written).
        unsafe {
            if let Err(e) = self.context.Map(&buffer, 0, D3D11_MAP_WRITE_DISCARD, 0, Some(&mut mapped)) {
                self.check_removed(e.code());
                return;
            }
            std::ptr::copy_nonoverlapping(data.as_ptr(), mapped.pData as *mut u8, data.len());
            self.context.Unmap(&buffer, 0);
        }
    }

    pub(super) fn push_uniforms(&mut self, data: &[u8]) {
        if !data.is_empty() {
            self.write_uniforms(data);
        }
    }

    /// The sampler state of a sampler (made once).
    fn sampler_state(&mut self, s: Sampler) -> Option<ID3D11SamplerState> {
        if let Some((_, state)) = self.samplers.iter().find(|(desc, _)| *desc == s) {
            return Some(state.clone());
        }
        // (Mipmaps: the nearest one, as Skia's FilterQuality::Medium and the other backends take; none: level 0.)
        let filter = match (s.filter, s.mipmaps) {
            (Filter::Linear, _) => D3D11_FILTER_MIN_MAG_LINEAR_MIP_POINT,
            (Filter::Nearest, _) => D3D11_FILTER_MIN_MAG_MIP_POINT,
        };
        let desc = D3D11_SAMPLER_DESC {
            Filter: filter,
            AddressU: dx_wrap(s.wrap_u),
            AddressV: dx_wrap(s.wrap_v),
            AddressW: D3D11_TEXTURE_ADDRESS_CLAMP,
            MipLODBias: 0.0,
            MaxAnisotropy: 1,
            ComparisonFunc: D3D11_COMPARISON_NEVER,
            BorderColor: [0.0; 4],
            MinLOD: 0.0,
            MaxLOD: if s.mipmaps { D3D11_FLOAT32_MAX } else { 0.0 },
        };
        let mut state = None;
        // SAFETY: a valid sampler description.
        unsafe { self.device.CreateSamplerState(&desc, Some(&mut state)) }.ok()?;
        let state = state?;
        self.samplers.push((s, state.clone()));
        Some(state)
    }

    pub(super) fn bind_texture(&mut self, slot: usize, id: TextureId, sampler: Sampler) {
        assert!(slot < MAX_TEXTURES, "set_texture: slot {slot} past {MAX_TEXTURES}");
        if self.bound[slot] == (Some(id), sampler) {
            return;
        }
        let Some(srv) = self.textures.get(id).and_then(|t| t.srv.clone()) else { return };
        let Some(state) = self.sampler_state(sampler) else { return };
        self.bound[slot] = (Some(id), sampler);
        // SAFETY: a slot within those every pipeline has; the view and sampler the device's.
        unsafe {
            self.context.PSSetShaderResources(slot as u32, Some(&[Some(srv)]));
            self.context.PSSetSamplers(slot as u32, Some(&[Some(state)]));
        }
    }

    pub(super) fn draw_instances(&mut self, instances: Option<BufferRef>, vertex_count: u32, instance_count: u32) {
        if instance_count == 0 || self.scissor_empty {
            return;
        }
        let stride = self.pipeline.as_ref().map_or(0, |p| p.stride);
        if let Some(b) = instances
            && stride > 0
        {
            let Some(chunk) = self.chunks.get(b.buffer() as usize) else { return };
            let buffer = Some(chunk.buffer.clone());
            let offset = b.offset() as u32;
            // SAFETY: the instances are in this frame's memory at their offset; the stride the pipeline's.
            unsafe { self.context.IASetVertexBuffers(0, 1, Some(&buffer), Some(&stride), Some(&offset)) };
        }
        // SAFETY: the pipeline's vertex shader makes each instance's vertices from the vertex index.
        unsafe { self.context.DrawInstanced(vertex_count, instance_count, 0, 0) };
    }

    pub(super) fn finish_pass(&mut self) {
        if self.target.take().is_some() {
            // SAFETY: the target unbound (a texture it is may be read next).
            unsafe { self.context.OMSetRenderTargets(None, None) };
        }
        self.time_done();
    }
}

/// A color's 16 bytes.
fn bytemuck_color(c: ClearColor) -> [u8; 16] {
    let mut out = [0u8; 16];
    for (o, v) in out.as_chunks_mut::<4>().0.iter_mut().zip([c.r, c.g, c.b, c.a]) {
        *o = v.to_le_bytes();
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn areas_are_cut_to_their_targets() {
        let bounds = IRect::new(0, 0, 48, 32);
        assert_eq!(intersect(IRect::new(-10, 0, 34, 100), bounds), IRect::new(0, 0, 24, 32));
        assert!(intersect(IRect::new(50, 0, 4, 4), bounds).is_empty());
        assert_eq!(bytemuck_color(ClearColor::WHITE)[..4], 1.0f32.to_le_bytes());
    }
}
