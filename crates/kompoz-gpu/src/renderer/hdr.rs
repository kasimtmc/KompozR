//! HDR on the window (stage 17 V7): what the renderer draws for ([`VideoTarget`]: an SDR target — an 8-bit frame,
//! HDR content tone mapped to SDR white — or an HDR one: the platform's swapchain in an HDR color space, the kept
//! frame half floats, values above 1.0 kept, SDR white 1.0), which bitmaps hold HDR content (the platform's cue to show
//! the window in an HDR color space: [`Renderer::hdr_content`], marked by the plug-ins that draw such content,
//! [`ContentContext::set_hdr`](super::ContentContext::set_hdr)), and what the platform shows encoded by
//! [`Renderer::present_hdr`] (scRGB, extended linear, HDR10's PQ). SDR content is the same in both: the UI's colors
//! are blended as they are stored either way. (Decoded video frames are drawn by the kompoz-video library's plug-in.)

use super::{Pass, Renderer};
pub use crate::device::HdrEncoding;
use crate::device::{
    BlendState, ClearColor, Filter, Format, IRect, Pipeline, PipelineDesc, PipelineId, Sampler, ShaderCode, TextureId,
    VertexAttribute, VertexFormat,
};
use crate::shaders::{QUAD_VERTICES, ShaderSource, VIDEO_PRESENT, VIDEO_VS, VideoPassUniforms, to_clip};
use kompoz_graphics::colorimetry::HdrMetadata;
use std::collections::HashMap;

const fn code(s: ShaderSource) -> ShaderCode {
    ShaderCode { spirv: s.spirv, msl: s.msl, wgsl: s.wgsl, hlsl: s.hlsl, entry: s.entry }
}

static PRESENT_VERTEX: ShaderCode = code(VIDEO_VS);
static PRESENT_FRAGMENT: ShaderCode = code(VIDEO_PRESENT);

/// What the renderer draws video for (the platform's, each frame: [`Renderer::set_video_target`]).
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct VideoTarget {
    /// The frame is shown on an HDR display in an HDR color space (its kept frame half floats, encoded by
    /// [`Renderer::present_hdr`]): HDR video keeps what is above SDR white, up to `peak_nits`. Else SDR: HDR video
    /// is tone mapped to SDR white.
    pub hdr: bool,
    /// The luminance SDR white (the UI's white, 1.0) is shown at, cd/m² (Windows' SDR content brightness, BT.2408's
    /// 203 by default).
    pub sdr_white_nits: f32,
    /// The brightest the display shows, cd/m² (HDR targets).
    pub peak_nits: f32,
    /// How many times SDR white the display shows now (HDR targets; Android's HDR/SDR ratio, macOS' current EDR
    /// headroom): what a picture's gain map is applied by. 1: none.
    pub headroom: f32,
    /// The frame is shown in a wide gamut without HDR ([`HdrEncoding::DisplayP3`]; its kept frame half floats): pictures
    /// keep their colors past sRGB's. Video is as on an SDR target (8-bit sRGB textures).
    pub wide_gamut: bool,
}

impl Default for VideoTarget {
    fn default() -> VideoTarget {
        VideoTarget { hdr: false, sdr_white_nits: 203.0, peak_nits: 203.0, headroom: 1.0, wide_gamut: false }
    }
}

/// A present pass: the frame it encodes and its uniforms.
#[derive(Debug)]
pub(super) struct PresentDraw {
    pub(super) frame: TextureId,
    pub(super) uniforms: VideoPassUniforms,
}

/// The renderer's HDR state.
#[derive(Debug, Default)]
pub(super) struct HdrState {
    pub(super) target: VideoTarget,
    /// The present pipelines, by the swapchain's format.
    present: HashMap<Format, Pipeline>,
    /// The bitmaps (by id) holding HDR content, with its metadata: HDR content the window shows while they live.
    pub(super) hdr_bitmaps: HashMap<u64, Option<HdrMetadata>>,
}

impl Renderer {
    /// What the platform shows video on from now on (SDR, or an HDR display's color space and luminances).
    pub fn set_video_target(&mut self, target: VideoTarget) {
        let before = std::mem::replace(&mut self.hdr.target, target);
        // (Layers kept hold their pictures as the display showed them.)
        if (before.hdr, before.headroom, before.wide_gamut) != (target.hdr, target.headroom, target.wide_gamut) {
            self.drop_kept_layers();
        }
    }

    /// What video is drawn for.
    pub fn video_target(&self) -> VideoTarget {
        self.hdr.target
    }

    /// Whether a bitmap holding HDR content (an HDR video's frame, PQ or HLG: playing or paused) is about, and the
    /// metadata of one's (the platform's cue to show the window in an HDR color space, where the display has one,
    /// and what to tell an HDR10 display).
    pub fn hdr_content(&self) -> Option<Option<HdrMetadata>> {
        self.hdr.hdr_bitmaps.values().next().copied()
    }

    /// Encodes `frame` (half floats, as an HDR target's frame is drawn: extended sRGB-encoded, 1.0 SDR white) into
    /// `target` (the swapchain's image in an HDR color space) as `encoding` says, turned by `quarter_turns`
    /// (clockwise, as [`blit`](Renderer::blit) turns), all of it. A pass of its own, outside targets.
    pub fn present_hdr(&mut self, frame: TextureId, target: TextureId, quarter_turns: i32, encoding: HdrEncoding) {
        let uniforms = VideoPassUniforms {
            map: [0.0, 0.0, 1.0, 1.0],
            chroma: [0.0, 0.0, 1.0, (quarter_turns & 3) as f32],
            tone: [
                match encoding {
                    HdrEncoding::ScRgb => 0.0,
                    HdrEncoding::ExtendedLinear => 1.0,
                    HdrEncoding::Pq => 2.0,
                    HdrEncoding::ExtendedSrgb => 3.0,
                    HdrEncoding::DisplayP3 => 4.0,
                },
                0.0,
                0.0,
                0.0,
            ],
            extra: [self.hdr.target.sdr_white_nits, 1.0, 0.0, 0.0],
            ..VideoPassUniforms::default()
        };
        let mut pass = Pass::new(target, None);
        pass.present = Some(PresentDraw { frame, uniforms });
        self.order.push(self.passes.len());
        self.passes.push(pass);
    }

    fn present_pipeline(&mut self, target: Format) -> Option<PipelineId> {
        if let Some(p) = self.hdr.present.get(&target) {
            return Some(p.id());
        }
        let mut desc = PipelineDesc::new(&PRESENT_VERTEX, &PRESENT_FRAGMENT);
        desc.instance_attributes = vec![VertexAttribute { location: 0, format: VertexFormat::Float4, offset: 0 }];
        desc.instance_stride = 16;
        desc.textures = 1;
        desc.blend = BlendState::OFF;
        desc.target = target;
        let pipeline = self.device.create_pipeline(&desc)?;
        let id = pipeline.id();
        self.hdr.present.insert(target, pipeline);
        Some(id)
    }

    /// Runs a present pass (see [`PresentDraw`]).
    pub(super) fn present_pass(&mut self, target: TextureId, draw: PresentDraw) {
        let Some(pipeline) = self.present_pipeline(target.format()) else { return };
        let (w, h) = (target.width(), target.height());
        let rect = [0.0f32, 0.0, w as f32, h as f32];
        let instance: Vec<u8> = rect.iter().flat_map(|v| v.to_ne_bytes()).collect();
        let buffer = self.device.write_frame_data(&instance, 16);
        let mut uniforms = draw.uniforms;
        uniforms.to_clip = to_clip(w as f32, h as f32, self.device.clip_y_down());
        let bytes: Vec<u8> = uniforms.floats().iter().flat_map(|v| v.to_ne_bytes()).collect();
        // (texel for pixel)
        let sampler = Sampler { filter: Filter::Nearest, ..Sampler::default() };
        self.device.begin_pass(target, Some(ClearColor::TRANSPARENT), &[draw.frame], None);
        self.device.set_pipeline(pipeline);
        self.device.set_uniforms(&bytes);
        self.device.set_texture(0, draw.frame, sampler);
        self.device.set_scissor(IRect::new(0, 0, w, h));
        self.device.draw(buffer, QUAD_VERTICES, 1);
        self.device.end_pass();
    }
}
