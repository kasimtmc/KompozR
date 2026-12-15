//! Video (stage 17 V7): a decoder's frame a bitmap holds ([`ImageBitmap::show_video_frame`]) made RGB on the GPU,
//! and a frame for an HDR display encoded for it.
//!
//! The frame's planes are imported where they are (the device's [`Device::import_video_frame`]: a dmabuf, an
//! `AHardwareBuffer`, a shared D3D11 texture, an `IOSurface`) or, a software decoder's in memory, uploaded plane by
//! plane (the one copy there is); a pass of shaders/video.slang then makes the bitmap's texture of them at the size
//! the bitmap is shown at — the visible part, turned and mirrored as the stream says, YCbCr made R'G'B' with the
//! frame's matrix, range and bit depth, chroma where its siting puts it, HDR (PQ, HLG) and wide gamut frames made
//! light, BT.709's primaries and tone mapped (BT.2390) to what the target shows. That texture is the bitmap's, as a
//! bitmap drawn into here is (its pixels read back when they are read): the video is drawn as any image is,
//! clipped, transformed, blended, under effects. It is made once per frame the decoder gives, not per frame drawn.
//! The frame is kept (its buffer the decoder's no longer) until the GPU is done with the pass that read it.
//!
//! HDR: the target the renderer draws for ([`VideoTarget`]) is SDR (an 8-bit frame: HDR video tone mapped to SDR
//! white) or HDR (the platform's swapchain in an HDR color space, the kept frame half floats: HDR video above 1.0,
//! SDR white). What the platform shows is then encoded by [`Renderer::present_hdr`] (scRGB, extended linear, or
//! HDR10's PQ). SDR content is the same in both: the UI's colors are blended as they are stored either way.

use super::{Pass, Renderer};
pub use crate::device::HdrEncoding;
use crate::device::{
    BlendState, ClearColor, Filter, Format, IRect, Pipeline, PipelineDesc, PipelineId, Sampler, ShaderCode, Texture,
    TextureId, TextureUsage, VertexAttribute, VertexFormat,
};
use crate::shaders::{QUAD_VERTICES, ShaderSource, VIDEO_FS, VIDEO_PRESENT, VIDEO_VS, VideoPassUniforms, to_clip};
use kompoz_graphics::ImageBitmap;
use kompoz_graphics::video::{
    ColorPrimaries, ColorTransfer, GpuVideoFrame, HdrMetadata, LutStage, PlaneLayout, VideoBuffer, VideoLut,
    VideoPixelFormat, cpu,
};
use std::collections::HashMap;
use std::sync::Arc;

const fn code(s: ShaderSource) -> ShaderCode {
    ShaderCode { spirv: s.spirv, msl: s.msl, wgsl: s.wgsl, hlsl: s.hlsl, entry: s.entry }
}

static VIDEO_VERTEX: ShaderCode = code(VIDEO_VS);
static VIDEO_FRAGMENT: ShaderCode = code(VIDEO_FS);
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

/// A video pass: the planes it samples (1 to 3), its uniforms, and what it keeps until the GPU is done.
#[derive(Debug)]
pub(super) struct VideoDraw {
    pub(super) planes: Vec<TextureId>,
    pub(super) uniforms: VideoPassUniforms,
    pub(super) present: bool,
    /// The sampler YCbCr conversion its plane is sampled through (an Android decoder's buffer), if any.
    pub(super) ycbcr: Option<u64>,
    /// (stage 17 V8) The colour transform's LUT atlas it samples, if any.
    pub(super) lut: Option<TextureId>,
    pub(super) keep: Option<Arc<GpuVideoFrame>>,
}

/// The renderer's video state.
#[derive(Debug, Default)]
pub(super) struct VideoState {
    pub(super) target: VideoTarget,
    /// The pipelines, by the target's format (`fs`'s) and the swapchain's (`present`'s).
    convert: HashMap<(Format, Option<u64>), Pipeline>,
    present: HashMap<(Format, Option<u64>), Pipeline>,
    /// The planes software decoders' frames are uploaded into, by bitmap (reused while their sizes stay).
    planes: HashMap<u64, Vec<Texture>>,
    /// The bitmaps (by id) holding an HDR frame, with its metadata: HDR content the window shows while they live.
    hdr_bitmaps: HashMap<u64, Option<HdrMetadata>>,
    /// (stage 17 V8) The LUT atlases, by the LUT's id, and the LUT each bitmap's texture was made with.
    luts: HashMap<u64, Texture>,
    bitmap_luts: HashMap<u64, u64>,
    /// The target each bitmap's HDR texture was made for (a paused video's made again as the display's range changes).
    bitmap_targets: HashMap<u64, VideoTarget>,
    /// (stage 17 V9) A page's video frames through a colour transform, by bitmap: the texture the LUT pass wrote
    /// from the browser's copy, the frame version and the LUT it was made of.
    web_graded: HashMap<u64, (Texture, u64, u64)>,
}

/// The texture formats a frame's planes are uploaded into, and whether its B and R come swapped (BGRA uploaded as
/// RGBA: its rows swap them back).
fn plane_formats(format: VideoPixelFormat) -> (&'static [Format], bool) {
    use VideoPixelFormat as P;
    match format {
        P::Nv12 => (&[Format::R8, Format::Rg8], false),
        P::P010 | P::P012 | P::P016 => (&[Format::R16, Format::Rg16], false),
        // (three planes of one value a sample, at any subsampling: each plane's texture at its own size)
        P::I420 | P::I422 | P::I444 | P::I440 => (&[Format::R8, Format::R8, Format::R8], false),
        P::I010 | P::I012 | P::I210 | P::I212 | P::I410 | P::I412 | P::I440_10 | P::I440_12 => {
            (&[Format::R16, Format::R16, Format::R16], false)
        }
        P::Gray8 => (&[Format::R8], false),
        P::Gray10 | P::Gray12 | P::Gray16 => (&[Format::R16], false),
        P::Bgra8 => (&[Format::Rgba8], true),
        P::Rgba8 => (&[Format::Rgba8], false),
        P::Rgb10a2 => (&[Format::Rgb10a2], false),
        P::Rgba16f => (&[Format::Rgba16f], false),
    }
}

/// H.273's primaries as video.slang numbers them.
fn primaries_code(p: ColorPrimaries) -> f32 {
    match p {
        ColorPrimaries::Bt709 => 0.0,
        ColorPrimaries::Bt2020 => 1.0,
        ColorPrimaries::DisplayP3 => 2.0,
        ColorPrimaries::Bt601_525 => 3.0,
        ColorPrimaries::Bt601_625 => 4.0,
        ColorPrimaries::Bt470M => 5.0,
        ColorPrimaries::Film => 6.0,
        ColorPrimaries::Xyz => 7.0,
        ColorPrimaries::DciP3 => 8.0,
        ColorPrimaries::Ebu3213 => 9.0,
    }
}

/// The uniforms that make `frame`'s planes (plane 0 `plane0` texels big) RGB for `target` (into a texture of
/// `out_hdr`: half floats, values past SDR white kept), `swapped`: its B and R swapped in the plane.
pub(super) fn convert_uniforms(
    frame: &GpuVideoFrame,
    plane0: (i32, i32),
    target: VideoTarget,
    out_hdr: bool,
    swapped: bool,
    converted: bool,
) -> VideoPassUniforms {
    let (tw, th) = (plane0.0.max(1) as f32, plane0.1.max(1) as f32);
    let (vx, vy, vw, vh) = frame.visible;
    let map = [vx as f32 / tw, vy as f32 / th, vw as f32 / tw, vh as f32 / th];
    // (A sampler YCbCr conversion's one texture: samples (Cr, Y, Cb) at the format's own depth, chroma centred
    // on zero and where it is sited already.)
    let mut rows = if converted {
        frame.color.ycbcr_to_rgb_converted(frame.format)
    } else {
        frame.color.ycbcr_to_rgb(frame.format)
    };
    if swapped {
        rows = [rows[2], rows[1], rows[0]];
    }
    let siting = frame.color.chroma_siting;
    // (Chroma at half the width: texel k is at luma 2k + ½ when sited left — not 2k + 1 —; at half the height, at
    // row 2k + ½ when sited at the top. Not subsampled that way (4:4:4, 4:2:2 down, 4:4:0 across): where luma is.)
    let (sx, sy) = frame.format.chroma_shift();
    let chroma_x = if sx > 0 && !siting.horizontal_center { 0.5 / tw } else { 0.0 };
    let chroma_y = if sy > 0 && siting.vertical_top { 0.5 / th } else { 0.0 };
    let orientation = (frame.quarter_turns & 3) + if frame.mirrored { 4 } else { 0 };
    // (an input LUT's output is in the colour it says: the conversion goes on from there)
    let lut = frame.lut();
    let input_lut = lut.as_ref().filter(|l| l.stage == LutStage::Input);
    let (c_transfer, c_primaries) = input_lut.map_or((frame.color.transfer, frame.color.primaries), |l| l.output);
    let transfer = match c_transfer {
        // (SDR in BT.709's primaries, and log footage — its code values as they are, unless a transform says
        // otherwise)
        t if cpu::shown_as_it_is(t, c_primaries) => 0.0,
        ColorTransfer::Log(_) => 0.0,
        ColorTransfer::Sdr => 1.0,
        ColorTransfer::Pq => 2.0,
        ColorTransfer::Hlg => 3.0,
        ColorTransfer::Linear => 4.0,
        ColorTransfer::Curve(curve) => 5.0 + curve.code() as f32,
    };
    let white = target.sdr_white_nits.max(1.0);
    let target_peak = if out_hdr { target.peak_nits.max(white) } else { white };
    // HLG's nominal peak: the display's (BT.2100), within what HLG is made for; 1000 cd/m² when tone mapped to SDR.
    let hlg_peak = if out_hdr { target_peak.clamp(400.0, 1000.0) } else { 1000.0 };
    let content_peak = match c_transfer {
        // (a log view's HDR output: rolled off to 1000 cd/m² by its table)
        ColorTransfer::Pq if input_lut.is_some() => 1000.0,
        // (the scene's peak where HDR10+ says it, else the content's)
        ColorTransfer::Pq | ColorTransfer::Linear => frame.content_peak(1000.0),
        ColorTransfer::Hlg => hlg_peak,
        _ => white,
    };
    // (Luma alone: sampled as three planes, its own texture bound for the others — the map's chroma columns zero.)
    let planes = match frame.format {
        _ if converted => 1.0,
        f if f.is_monochrome() => 3.0,
        f => f.planes() as f32,
    };
    let (stage, size) = match &lut {
        Some(l) => (if l.stage == LutStage::Input { 1.0 } else { 2.0 }, l.lut.size as f32),
        None => (0.0, 0.0),
    };
    let (chroma_x, chroma_y) = if converted { (0.0, 0.0) } else { (chroma_x, chroma_y) };
    VideoPassUniforms {
        to_clip: [0.0; 4],
        map,
        rows,
        // (stage 18: the matrix's step, for those that aren't a matrix of R'G'B': the rows are then its own.)
        chroma: [
            chroma_x,
            chroma_y,
            planes + 4.0 * stage + 16.0 * frame.color.matrix_step(frame.format).code() as f32,
            orientation as f32 + 8.0 * size,
        ],
        tone: [transfer, primaries_code(c_primaries), content_peak, target_peak],
        // (A linear frame is scRGB: 1.0 = 80 cd/m².)
        extra: [white, if out_hdr { 1.0 } else { 0.0 }, hlg_peak, 80.0 / white],
    }
}

impl Renderer {
    /// What the platform shows video on from now on (SDR, or an HDR display's color space and luminances).
    pub fn set_video_target(&mut self, target: VideoTarget) {
        let before = std::mem::replace(&mut self.video.target, target);
        // (Layers kept hold their pictures as the display showed them.)
        if (before.hdr, before.headroom, before.wide_gamut) != (target.hdr, target.headroom, target.wide_gamut) {
            self.drop_kept_layers();
        }
    }

    /// What video is drawn for.
    pub fn video_target(&self) -> VideoTarget {
        self.video.target
    }

    /// Whether a bitmap holding an HDR frame (PQ or HLG) is about — a video showing, playing or paused —, and the
    /// metadata of one's (the platform's cue to show the window in an HDR color space, where the display has one,
    /// and what to tell an HDR10 display).
    pub fn hdr_content(&self) -> Option<Option<HdrMetadata>> {
        self.video.hdr_bitmaps.values().next().copied()
    }

    /// The texture of a bitmap holding a decoder's frame ([`ImageBitmap::show_video_frame`]): the one it had while
    /// that is of its size and was made of this version for this target, else made now (by a pass that runs ahead of
    /// the frame's other passes that draw it). None where the frame's buffer can't be imported here (nothing is
    /// drawn of it then).
    pub(super) fn video_texture(
        &mut self,
        image: &ImageBitmap,
        frame: Arc<GpuVideoFrame>,
        version: u64,
    ) -> Option<TextureId> {
        if let VideoBuffer::Web { source } = frame.buffer {
            // (the browser's copy of an HDR element into half floats keeps what is past SDR white, for an HDR
            // canvas)
            if frame.is_hdr() {
                self.video.hdr_bitmaps.insert(image.id(), frame.color.hdr);
            } else {
                self.video.hdr_bitmaps.remove(&image.id());
            }
            let hdr = frame.is_hdr() && self.video.target.hdr;
            let copied = self.external_texture(image, source, version, hdr)?;
            // (stage 17 V9) A colour transform: the browser's copy (the element's RGB) through video.slang's LUT
            // stage into a texture of the bitmap's own, as every engine's frames go.
            return match frame.lut() {
                Some(lut) if !hdr => self.graded_web_texture(image, &frame, copied, version, &lut).or(Some(copied)),
                _ => Some(copied),
            };
        }
        if frame.is_hdr() {
            self.video.hdr_bitmaps.insert(image.id(), frame.color.hdr);
        } else {
            self.video.hdr_bitmaps.remove(&image.id());
        }
        let out_hdr = frame.is_hdr() && self.video.target.hdr;
        let format = if out_hdr { Format::Rgba16f } else { Format::Rgba8 };
        let (w, h) = (image.width(), image.height());
        let reused = self.images.textures.get(&image.id()).filter(|t| {
            t.kept && !t.mipmapped && t.texture.width() == w && t.texture.height() == h && t.texture.format() == format
        });
        let lut = frame.lut();
        let lut_id = lut.as_ref().map_or(0, |l| l.id);
        if let Some(t) = reused
            && t.version == version
            && self.video.bitmap_luts.get(&image.id()).copied().unwrap_or(0) == lut_id
            && (!out_hdr || self.video.bitmap_targets.get(&image.id()) == Some(&self.video.target))
        {
            return Some(t.texture.id());
        }
        let reused = reused.map(|t| t.texture.id());
        let lut_texture = match &lut {
            Some(l) => Some(self.lut_texture(l)?),
            None => None,
        };
        self.video.bitmap_luts.insert(image.id(), lut_id);
        self.video.bitmap_targets.insert(image.id(), self.video.target);
        let (planes, swapped) = self.video_planes(image.id(), &frame)?;
        let fresh = match reused {
            Some(_) => None,
            None => {
                Some(self.device.create_texture(w, h, format, TextureUsage::SAMPLED | TextureUsage::RENDER_TARGET)?)
            }
        };
        let id = reused.or(fresh.as_ref().map(Texture::id))?;
        let plane0 = (planes[0].width(), planes[0].height());
        let ycbcr = self.device.sampler_conversion(planes[0]);
        let uniforms = convert_uniforms(&frame, plane0, self.video.target, out_hdr, swapped, ycbcr.is_some());
        let mut pass = Pass::new(id, None);
        pass.video = Some(VideoDraw { planes, uniforms, present: false, ycbcr, lut: lut_texture, keep: Some(frame) });
        self.order.push(self.passes.len());
        self.passes.push(pass);
        match fresh {
            Some(texture) => {
                let entry = super::image::ImageTexture {
                    texture,
                    token: image.downgrade(),
                    mipmapped: false,
                    version,
                    kept: true,
                    colors: None,
                };
                if let Some(before) = self.images.textures.insert(image.id(), entry) {
                    self.images.retired.push(before.texture);
                }
            }
            None => {
                if let Some(t) = self.images.textures.get_mut(&image.id()) {
                    t.version = version;
                }
            }
        }
        Some(id)
    }

    /// (stage 17 V9) A page's frame copied by the browser (`copied`, RGB) converted again by the LUT pass with
    /// `lut`, into a texture kept for the bitmap (made again only for a new frame or another LUT).
    fn graded_web_texture(
        &mut self,
        image: &ImageBitmap,
        frame: &Arc<GpuVideoFrame>,
        copied: TextureId,
        version: u64,
        lut: &Arc<VideoLut>,
    ) -> Option<TextureId> {
        let (w, h) = (image.width(), image.height());
        if let Some((t, v, l)) = self.video.web_graded.get(&image.id())
            && *v == version
            && *l == lut.id
            && t.width() == w
            && t.height() == h
        {
            return Some(t.id());
        }
        let lut_texture = self.lut_texture(lut)?;
        let keep = self.video.web_graded.get(&image.id()).filter(|(t, _, _)| t.width() == w && t.height() == h);
        let id = match keep {
            Some((t, _, _)) => t.id(),
            None => {
                let texture = self.device.create_texture(
                    w,
                    h,
                    Format::Rgba8,
                    TextureUsage::SAMPLED | TextureUsage::RENDER_TARGET,
                )?;
                let id = texture.id();
                if let Some((before, _, _)) = self.video.web_graded.insert(image.id(), (texture, version, lut.id)) {
                    self.images.retired.push(before);
                }
                id
            }
        };
        if let Some(entry) = self.video.web_graded.get_mut(&image.id()) {
            entry.1 = version;
            entry.2 = lut.id;
        }
        let uniforms = convert_uniforms(frame, (frame.width, frame.height), self.video.target, false, false, false);
        let mut pass = Pass::new(id, None);
        pass.video = Some(VideoDraw {
            planes: vec![copied],
            uniforms,
            present: false,
            ycbcr: None,
            lut: Some(lut_texture),
            keep: Some(frame.clone()),
        });
        self.order.push(self.passes.len());
        self.passes.push(pass);
        Some(id)
    }

    /// The frame's planes as textures, and whether B and R come swapped: imported by the device, or a software
    /// decoder's uploaded (into textures kept for the bitmap `bitmap` while the sizes stay).
    fn video_planes(&mut self, bitmap: u64, frame: &GpuVideoFrame) -> Option<(Vec<TextureId>, bool)> {
        let VideoBuffer::Planes { data, planes } = &frame.buffer else {
            let Some(planes) = self.device.import_video_frame(frame) else {
                // (the engine told: it gives its frames another way from now on)
                kompoz_graphics::video::report_import_failure();
                return None;
            };
            // (a sampler YCbCr conversion's texture is all of a frame's planes)
            let whole = planes.len() >= frame.format.planes() || self.device.sampler_conversion(planes[0]).is_some();
            return whole.then_some((planes, false));
        };
        let data: &[u8] = (**data).as_ref();
        if !frame.planes_fit() {
            return None;
        }
        let (wanted, swapped) = plane_formats(frame.format);
        // (16-bit planes where the device has no 16-bit normalized textures — WebGPU's core —: half floats, each
        // value converted as it is uploaded; luma alone, chroma's two in an RGBA one.)
        let formats: Vec<Format> = wanted
            .iter()
            .map(|&f| match f {
                Format::R16 if !self.device.supports_format(f) => Format::R16f,
                Format::Rg16 if !self.device.supports_format(f) => Format::Rgba16f,
                f => f,
            })
            .collect();
        let sizes: Vec<(i32, i32)> =
            (0..formats.len()).map(|i| frame.format.plane_size(i, frame.width, frame.height)).collect();
        let fits = self.video.planes.get(&bitmap).is_some_and(|kept| {
            kept.len() == formats.len()
                && kept
                    .iter()
                    .zip(formats.iter().zip(&sizes))
                    .all(|(t, (&f, &(w, h)))| t.format() == f && t.width() == w && t.height() == h)
        });
        if !fits {
            let mut made = Vec::new();
            for (&f, &(w, h)) in formats.iter().zip(&sizes) {
                made.push(self.device.create_texture(w, h, f, TextureUsage::SAMPLED)?);
            }
            self.video.planes.insert(bitmap, made);
        }
        let ids: Vec<TextureId> = self.video.planes[&bitmap].iter().map(Texture::id).collect();
        for (i, (&id, &PlaneLayout { offset, stride })) in ids.iter().zip(planes).enumerate() {
            let (w, h) = sizes[i];
            if formats[i] == wanted[i] {
                self.device.upload(id, IRect::new(0, 0, w, h), &data[offset..], stride);
                continue;
            }
            let (channels, out_channels) = if wanted[i] == Format::Rg16 { (2, 4) } else { (1, 1) };
            let mut halves = Vec::with_capacity(w as usize * h as usize * out_channels * 2);
            for y in 0..h as usize {
                let row = &data[offset + y * stride..];
                for x in 0..w as usize {
                    for c in 0..out_channels {
                        let v = if c < channels {
                            let at = (x * channels + c) * 2;
                            u16::from_le_bytes([row[at], row[at + 1]]) as f32 / 65535.0
                        } else {
                            1.0 // (blue, alpha: unread)
                        };
                        halves.extend_from_slice(&super::image::to_half(v).to_ne_bytes());
                    }
                }
            }
            self.device.upload(id, IRect::new(0, 0, w, h), &halves, w as usize * out_channels * 2);
        }
        Some((ids, swapped))
    }

    /// Bitmaps gone: their planes go too (and LUTs no bitmap uses any more).
    pub(super) fn forget_video_planes(&mut self) {
        let textures = &self.images.textures;
        self.video.planes.retain(|id, _| textures.contains_key(id));
        self.video.hdr_bitmaps.retain(|id, _| textures.contains_key(id));
        self.video.bitmap_luts.retain(|id, _| textures.contains_key(id));
        self.video.bitmap_targets.retain(|id, _| textures.contains_key(id));
        let gone: Vec<u64> = self.video.web_graded.keys().copied().filter(|id| !textures.contains_key(id)).collect();
        for id in gone {
            if let Some((t, _, _)) = self.video.web_graded.remove(&id) {
                self.images.retired.push(t);
            }
        }
        let mut used: Vec<u64> = self.video.bitmap_luts.values().copied().collect();
        used.extend(self.video.web_graded.values().map(|g| g.2));
        let gone: Vec<u64> = self.video.luts.keys().copied().filter(|id| !used.contains(id)).collect();
        for id in gone {
            if let Some(t) = self.video.luts.remove(&id) {
                self.images.retired.push(t);
            }
        }
    }

    /// The atlas of `lut` (its N blue slices side by side: N² × N half floats), made once per LUT.
    fn lut_texture(&mut self, lut: &VideoLut) -> Option<TextureId> {
        if let Some(t) = self.video.luts.get(&lut.id) {
            return Some(t.id());
        }
        let n = lut.lut.size;
        let unit = lut.lut.domain == ([0.0; 3], [1.0; 3]);
        let mut halves = Vec::with_capacity(n * n * n * 8);
        for g in 0..n {
            for b in 0..n {
                for r in 0..n {
                    let v = if unit {
                        lut.lut.table[(b * n + g) * n + r]
                    } else {
                        // (a table over another domain: sampled at the grid's 0..1 inputs)
                        let k = (n - 1) as f32;
                        lut.lut.sample([r as f32 / k, g as f32 / k, b as f32 / k])
                    };
                    for x in [v[0], v[1], v[2], 1.0] {
                        halves.extend_from_slice(&super::image::to_half(x).to_ne_bytes());
                    }
                }
            }
        }
        let (w, h) = ((n * n) as i32, n as i32);
        let texture = self.device.create_texture(w, h, Format::Rgba16f, TextureUsage::SAMPLED)?;
        self.device.upload(texture.id(), IRect::new(0, 0, w, h), &halves, w as usize * 8);
        let id = texture.id();
        // (a few transforms at most are about: old ones go once no bitmap uses them — forget_video_planes)
        self.video.luts.insert(lut.id, texture);
        Some(id)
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
            extra: [self.video.target.sdr_white_nits, 1.0, 0.0, 0.0],
            ..VideoPassUniforms::default()
        };
        let mut pass = Pass::new(target, None);
        pass.video =
            Some(VideoDraw { planes: vec![frame], uniforms, present: true, ycbcr: None, lut: None, keep: None });
        self.order.push(self.passes.len());
        self.passes.push(pass);
    }

    fn video_pipeline(&mut self, target: Format, present: bool, ycbcr: Option<u64>) -> Option<PipelineId> {
        let map = if present { &self.video.present } else { &self.video.convert };
        if let Some(p) = map.get(&(target, ycbcr)) {
            return Some(p.id());
        }
        let mut desc = PipelineDesc::new(&VIDEO_VERTEX, if present { &PRESENT_FRAGMENT } else { &VIDEO_FRAGMENT });
        desc.instance_attributes = vec![VertexAttribute { location: 0, format: VertexFormat::Float4, offset: 0 }];
        desc.instance_stride = 16;
        desc.textures = if present { 1 } else { 4 };
        desc.ycbcr_layout = ycbcr;
        desc.blend = BlendState::OFF;
        desc.target = target;
        let pipeline = self.device.create_pipeline(&desc)?;
        let id = pipeline.id();
        if present { &mut self.video.present } else { &mut self.video.convert }.insert((target, ycbcr), pipeline);
        Some(id)
    }

    /// Runs a video pass (see [`VideoDraw`]).
    pub(super) fn video_pass(&mut self, target: TextureId, draw: VideoDraw) {
        let Some(pipeline) = self.video_pipeline(target.format(), draw.present, draw.ycbcr) else { return };
        let (w, h) = (target.width(), target.height());
        let rect = [0.0f32, 0.0, w as f32, h as f32];
        let instance: Vec<u8> = rect.iter().flat_map(|v| v.to_ne_bytes()).collect();
        let buffer = self.device.write_frame_data(&instance, 16);
        let mut uniforms = draw.uniforms;
        uniforms.to_clip = to_clip(w as f32, h as f32, self.device.clip_y_down());
        let bytes: Vec<u8> = uniforms.floats().iter().flat_map(|v| v.to_ne_bytes()).collect();
        // (Bilinear: the frame is scaled to the size it is shown at; the present pass is texel for pixel.)
        let filter = if draw.present { Filter::Nearest } else { Filter::Linear };
        let sampler = Sampler { filter, ..Sampler::default() };
        // (what the pass samples, made readable for it: the planes and the LUT's atlas)
        let mut sampled = draw.planes.clone();
        if !draw.present {
            sampled.push(draw.lut.unwrap_or(self.white.id()));
        }
        self.device.begin_pass(target, Some(ClearColor::TRANSPARENT), &sampled, None);
        self.device.set_pipeline(pipeline);
        self.device.set_uniforms(&bytes);
        let slots = if draw.present { 1 } else { 3 };
        for slot in 0..slots {
            // (Planes a format hasn't: its first bound again, unread — a YCbCr conversion's texture only where its
            // immutable sampler is: the white texel elsewhere.)
            let unread = if draw.ycbcr.is_some() { self.white.id() } else { draw.planes[0] };
            let plane = draw.planes.get(slot).copied().unwrap_or(unread);
            self.device.set_texture(slot, plane, sampler);
        }
        if !draw.present {
            // (the LUT's atlas, linearly filtered; the white texel, unread, without one)
            let lut = draw.lut.unwrap_or(self.white.id());
            self.device.set_texture(3, lut, Sampler { filter: Filter::Linear, ..Sampler::default() });
        }
        self.device.set_scissor(IRect::new(0, 0, w, h));
        self.device.draw(buffer, QUAD_VERTICES, 1);
        self.device.end_pass();
        if let Some(frame) = draw.keep {
            self.device.keep_until_done(Box::new(frame));
        }
    }
}
