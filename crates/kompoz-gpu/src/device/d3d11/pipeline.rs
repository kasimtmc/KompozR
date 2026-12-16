//! Pipelines: a vertex and a pixel shader (their HLSL compiled: [`super::shader`]), the instances' input layout
//! (attribute `location` at semantic `KZ<location>`, one step an instance) and a blend state; made on any thread
//! ([`Maker`] is the device's [`PipelineFactory`]: a Direct3D 11 device is free-threaded), held by id. Direct3D 11's
//! pipeline state doesn't name the target's format: one pipeline draws into any.

use super::SharedDevice;
use super::shader::ShaderCache;
use crate::device::{
    BlendFactor, BlendOp, BlendState, Pipeline, PipelineDesc, PipelineFactory, PipelineId, RetiredQueue, ShaderCode,
    VertexFormat,
};
use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use windows::Win32::Graphics::Direct3D11::{
    D3D11_BLEND, D3D11_BLEND_DESC, D3D11_BLEND_DEST_ALPHA, D3D11_BLEND_DEST_COLOR, D3D11_BLEND_INV_DEST_ALPHA,
    D3D11_BLEND_INV_DEST_COLOR, D3D11_BLEND_INV_SRC_ALPHA, D3D11_BLEND_INV_SRC_COLOR, D3D11_BLEND_ONE, D3D11_BLEND_OP,
    D3D11_BLEND_OP_ADD, D3D11_BLEND_OP_MAX, D3D11_BLEND_OP_MIN, D3D11_BLEND_OP_REV_SUBTRACT, D3D11_BLEND_OP_SUBTRACT,
    D3D11_BLEND_SRC_ALPHA, D3D11_BLEND_SRC_COLOR, D3D11_BLEND_ZERO, D3D11_COLOR_WRITE_ENABLE_ALL,
    D3D11_INPUT_ELEMENT_DESC, D3D11_INPUT_PER_INSTANCE_DATA, D3D11_RENDER_TARGET_BLEND_DESC, ID3D11BlendState,
    ID3D11InputLayout, ID3D11PixelShader, ID3D11VertexShader,
};
use windows::Win32::Graphics::Dxgi::Common::{
    DXGI_FORMAT, DXGI_FORMAT_R32_FLOAT, DXGI_FORMAT_R32G32_FLOAT, DXGI_FORMAT_R32G32B32_FLOAT,
    DXGI_FORMAT_R32G32B32A32_FLOAT, DXGI_FORMAT_R32G32B32A32_UINT,
};
use windows::core::PCSTR;

/// A pipeline's Direct3D objects.
pub(super) struct DxPipeline {
    pub vertex: ID3D11VertexShader,
    pub pixel: ID3D11PixelShader,
    pub layout: Option<ID3D11InputLayout>,
    pub blend: ID3D11BlendState,
    /// An instance's size in bytes (0: none).
    pub stride: u32,
}

// SAFETY: Direct3D 11's device objects (shaders, layouts, states) are free-threaded: immutable once made, used by the
// device's one context on the render thread, released from any.
unsafe impl Send for DxPipeline {}
// SAFETY: as above.
unsafe impl Sync for DxPipeline {}

fn dx_vertex_format(format: VertexFormat) -> DXGI_FORMAT {
    match format {
        VertexFormat::Float => DXGI_FORMAT_R32_FLOAT,
        VertexFormat::Float2 => DXGI_FORMAT_R32G32_FLOAT,
        VertexFormat::Float3 => DXGI_FORMAT_R32G32B32_FLOAT,
        VertexFormat::Float4 => DXGI_FORMAT_R32G32B32A32_FLOAT,
        VertexFormat::UInt4 => DXGI_FORMAT_R32G32B32A32_UINT,
    }
}

fn dx_factor(factor: BlendFactor) -> D3D11_BLEND {
    match factor {
        BlendFactor::Zero => D3D11_BLEND_ZERO,
        BlendFactor::One => D3D11_BLEND_ONE,
        BlendFactor::SrcAlpha => D3D11_BLEND_SRC_ALPHA,
        BlendFactor::OneMinusSrcAlpha => D3D11_BLEND_INV_SRC_ALPHA,
        BlendFactor::DstAlpha => D3D11_BLEND_DEST_ALPHA,
        BlendFactor::OneMinusDstAlpha => D3D11_BLEND_INV_DEST_ALPHA,
        BlendFactor::SrcColor => D3D11_BLEND_SRC_COLOR,
        BlendFactor::OneMinusSrcColor => D3D11_BLEND_INV_SRC_COLOR,
        BlendFactor::DstColor => D3D11_BLEND_DEST_COLOR,
        BlendFactor::OneMinusDstColor => D3D11_BLEND_INV_DEST_COLOR,
    }
}

fn dx_op(op: BlendOp) -> D3D11_BLEND_OP {
    match op {
        BlendOp::Add => D3D11_BLEND_OP_ADD,
        BlendOp::Subtract => D3D11_BLEND_OP_SUBTRACT,
        BlendOp::ReverseSubtract => D3D11_BLEND_OP_REV_SUBTRACT,
        BlendOp::Min => D3D11_BLEND_OP_MIN,
        BlendOp::Max => D3D11_BLEND_OP_MAX,
    }
}

/// Direct3D 11's blend description of a blend state (Min and Max take no factors: Direct3D wants One there).
pub(super) fn blend_desc(blend: &BlendState) -> D3D11_BLEND_DESC {
    let factor = |op: BlendOp, f: BlendFactor| {
        if matches!(op, BlendOp::Min | BlendOp::Max) { D3D11_BLEND_ONE } else { dx_factor(f) }
    };
    let target = D3D11_RENDER_TARGET_BLEND_DESC {
        BlendEnable: blend.enabled.into(),
        SrcBlend: factor(blend.color_op, blend.src_color),
        DestBlend: factor(blend.color_op, blend.dst_color),
        BlendOp: dx_op(blend.color_op),
        SrcBlendAlpha: factor(blend.alpha_op, alpha_factor(blend.src_alpha)),
        DestBlendAlpha: factor(blend.alpha_op, alpha_factor(blend.dst_alpha)),
        BlendOpAlpha: dx_op(blend.alpha_op),
        RenderTargetWriteMask: D3D11_COLOR_WRITE_ENABLE_ALL.0 as u8,
    };
    D3D11_BLEND_DESC {
        AlphaToCoverageEnable: false.into(),
        IndependentBlendEnable: false.into(),
        RenderTarget: [target; 8],
    }
}

/// An alpha blend factor as Direct3D takes it: its color factors (SrcColor…) aren't valid for alpha, where the
/// alpha's are the same.
fn alpha_factor(f: BlendFactor) -> BlendFactor {
    match f {
        BlendFactor::SrcColor => BlendFactor::SrcAlpha,
        BlendFactor::OneMinusSrcColor => BlendFactor::OneMinusSrcAlpha,
        BlendFactor::DstColor => BlendFactor::DstAlpha,
        BlendFactor::OneMinusDstColor => BlendFactor::OneMinusDstAlpha,
        other => other,
    }
}

/// Makes pipelines, on the device's thread and others, and holds them by id.
pub(super) struct Maker {
    device: SharedDevice,
    pub shaders: ShaderCache,
    pipelines: Mutex<HashMap<u64, Arc<DxPipeline>>>,
    next: AtomicU64,
    retired: Arc<RetiredQueue>,
    /// A pipeline couldn't be made (counted as a validation error: tests want none).
    pub failed: AtomicU64,
    /// Made since the shader cache was last kept.
    pub made: AtomicBool,
}

impl Maker {
    pub fn new(device: SharedDevice, shaders: ShaderCache, retired: Arc<RetiredQueue>) -> Maker {
        Maker {
            device,
            shaders,
            pipelines: Mutex::new(HashMap::new()),
            next: AtomicU64::new(0),
            retired,
            failed: AtomicU64::new(0),
            made: AtomicBool::new(false),
        }
    }

    /// The Direct3D objects of `desc`.
    pub fn objects(&self, desc: &PipelineDesc<'_>) -> Option<DxPipeline> {
        let made = self.try_objects(desc);
        if made.is_none() {
            self.failed.fetch_add(1, Ordering::Relaxed);
        }
        made
    }

    fn try_objects(&self, desc: &PipelineDesc<'_>) -> Option<DxPipeline> {
        let code = |s: &ShaderCode, profile: &str, constants: &[i32]| {
            if s.hlsl.is_empty() {
                crate::device::log(&format!("kompoz: Direct3D 11: {} has no HLSL", s.entry));
                return None;
            }
            self.shaders.compile(s.hlsl, s.entry, profile, constants)
        };
        let vs_code = code(desc.vertex, "vs_5_0", &[])?;
        let ps_code = code(desc.fragment, "ps_5_0", &desc.constants)?;
        self.made.store(true, Ordering::Relaxed);
        let device = &self.device.0;
        let mut vertex = None;
        let mut pixel = None;
        let mut blend = None;
        // SAFETY: bytecode the compiler made for these stages; no class linkage; the objects written are ours.
        unsafe {
            device.CreateVertexShader(&vs_code, None, Some(&mut vertex)).ok()?;
            device.CreatePixelShader(&ps_code, None, Some(&mut pixel)).ok()?;
            device.CreateBlendState(&blend_desc(&desc.blend), Some(&mut blend)).ok()?;
        }
        let mut layout = None;
        if !desc.instance_attributes.is_empty() {
            let elements: Vec<D3D11_INPUT_ELEMENT_DESC> = desc
                .instance_attributes
                .iter()
                .map(|a| D3D11_INPUT_ELEMENT_DESC {
                    SemanticName: PCSTR(c"KZ".as_ptr().cast()),
                    SemanticIndex: a.location,
                    Format: dx_vertex_format(a.format),
                    InputSlot: 0,
                    AlignedByteOffset: a.offset,
                    InputSlotClass: D3D11_INPUT_PER_INSTANCE_DATA,
                    InstanceDataStepRate: 1,
                })
                .collect();
            // SAFETY: the elements name a static string; the vertex shader's bytecode holds its input signature.
            unsafe { device.CreateInputLayout(&elements, &vs_code, Some(&mut layout)) }.ok()?;
        }
        Some(DxPipeline { vertex: vertex?, pixel: pixel?, layout, blend: blend?, stride: desc.instance_stride })
    }

    /// A pipeline for `desc`, by id.
    pub fn make(&self, desc: &PipelineDesc<'_>) -> Option<Pipeline> {
        let made = self.objects(desc)?;
        let id = self.next.fetch_add(1, Ordering::Relaxed) + 1;
        self.pipelines.lock().unwrap_or_else(|e| e.into_inner()).insert(id, Arc::new(made));
        Some(Pipeline::new(PipelineId::new(id), self.retired.clone()))
    }

    /// The pipeline of an id (none if it is gone).
    pub fn get(&self, id: PipelineId) -> Option<Arc<DxPipeline>> {
        self.pipelines.lock().unwrap_or_else(|e| e.into_inner()).get(&id.raw()).cloned()
    }

    /// The pipeline out of the table (Direct3D releases what the GPU still uses once it is done).
    pub fn remove(&self, id: PipelineId) {
        self.pipelines.lock().unwrap_or_else(|e| e.into_inner()).remove(&id.raw());
    }

    /// Every pipeline let go of (the device going, or lost).
    pub fn clear(&self) {
        self.pipelines.lock().unwrap_or_else(|e| e.into_inner()).clear();
    }
}

impl PipelineFactory for Maker {
    fn create_pipeline(&self, desc: &PipelineDesc<'_>) -> Option<Pipeline> {
        self.make(desc)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn blends_are_direct3ds() {
        let d = blend_desc(&BlendState::SRC_OVER).RenderTarget[0];
        assert!(d.BlendEnable.as_bool());
        assert_eq!(
            (d.SrcBlend, d.DestBlend, d.BlendOp),
            (D3D11_BLEND_ONE, D3D11_BLEND_INV_SRC_ALPHA, D3D11_BLEND_OP_ADD)
        );
        let mut min =
            BlendState::factors(BlendFactor::DstColor, BlendFactor::Zero, BlendFactor::SrcColor, BlendFactor::Zero);
        min.color_op = BlendOp::Min;
        let d = blend_desc(&min).RenderTarget[0];
        // (Min takes no factors: One; alpha's color factors are its alpha's.)
        assert_eq!((d.SrcBlend, d.DestBlend, d.BlendOp), (D3D11_BLEND_ONE, D3D11_BLEND_ONE, D3D11_BLEND_OP_MIN));
        assert_eq!(d.SrcBlendAlpha, D3D11_BLEND_SRC_ALPHA);
        assert!(!blend_desc(&BlendState::OFF).RenderTarget[0].BlendEnable.as_bool());
    }
}
