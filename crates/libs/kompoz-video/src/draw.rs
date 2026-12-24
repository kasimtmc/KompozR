//! Video on the GPU renderer (stage 17 V7; a plug-in of kompoz-gpu's renderer since stage 20): a decoder's frame a
//! bitmap holds ([`VideoBitmap::show_video_frame`]) made RGB on the GPU, through the renderer's content drawers
//! ([`kompoz_gpu::renderer::ContentDrawer`]).
//!
//! The frame's planes are imported where they are (the device's [`Device::import_external`]: a dmabuf, an
//! `AHardwareBuffer`, a shared D3D11 texture, an `IOSurface`) or, a software decoder's in memory, uploaded plane by
//! plane (the one copy there is); a pass of shaders/video.slang's conversion then makes the bitmap's texture of them
//! at the size the bitmap is shown at — the visible part, turned and mirrored as the stream says, YCbCr made R'G'B'
//! with the frame's matrix, range and bit depth, chroma where its siting puts it, HDR (PQ, HLG) and wide gamut frames
//! made light, BT.709's primaries and tone mapped (BT.2390) to what the target shows. That texture is the bitmap's, as
//! a bitmap drawn into is (its pixels read back when they are read): the video is drawn as any image is, clipped,
//! transformed, blended, under effects. It is made once per frame the decoder gives, not per frame drawn. The frame
//! is kept (its buffer the decoder's no longer) until the GPU is done with the pass that read it. A page's `<video>`
//! (the web's) is copied by the browser instead, through the colour transform's LUT pass where it has one.
//!
//! (stage 20) video.slang is this crate's (`shaders/`, compiled by `cargo xtask shaders` as kompoz-gpu's are): its
//! pipelines are made here, on this plug-in's state on each renderer, so an app without video builds and carries
//! none of it.

use crate::shaders::{VIDEO_FS, VIDEO_VS};
use crate::{
    ColorPrimaries, ColorTransfer, GpuVideoFrame, LutStage, PlaneLayout, VideoBuffer, VideoLut, VideoPixelFormat, cpu,
};
use kompoz_gpu::device::{
    BlendState, ClearColor, Device, Filter, Format, IRect, Pipeline, PipelineDesc, PipelineId, Sampler, ShaderCode,
    Texture, TextureId, TextureUsage, VertexAttribute, VertexFormat,
};
use kompoz_gpu::renderer::{
    Content, ContentContext, ContentDrawer, ContentState, VideoTarget, register_content_drawer,
};
use kompoz_gpu::shaders::{GpuData, QUAD_VERTICES, to_clip};
use kompoz_graphics::ImageBitmap;
use std::any::Any;
use std::collections::HashMap;
use std::sync::{Arc, Once};

static VIDEO_VERTEX: ShaderCode = VIDEO_VS.code();
static VIDEO_FRAGMENT: ShaderCode = VIDEO_FS.code();

/// A video pass's uniforms (video.slang's Uniforms: eight float4s, 128 bytes), for its `fs` (a frame made RGB). Its
/// instance is an effect pass's ([`EffectInstance`](kompoz_gpu::shaders::EffectInstance)).
#[derive(Clone, Copy, PartialEq, Debug, Default)]
pub struct VideoPassUniforms {
    /// clip = position * to_clip.xy + to_clip.zw.
    pub to_clip: [f32; 4],
    /// The visible part in plane 0's texture coordinates: x, y, width, height.
    pub map: [f32; 4],
    /// R', G', B' from the samples (Y, Cb, Cr; RGB's channels): `dot(row.xyz, sample) + row.w`.
    pub rows: [[f32; 4]; 3],
    /// The chroma samples' offset from luma's (plane 0's texture coordinates), the planes (1, 2, 3) + 4 × the LUT's
    /// stage + 16 × the matrix step, the quarter turns + 4 if mirrored + 8 × the LUT's size.
    pub chroma: [f32; 4],
    /// The transfer (0 as it is, 1 SDR, 2 PQ, 3 HLG, 4 linear, 5 and on the other SDR curves), the primaries (0
    /// BT.709, 1 BT.2020, 2 P3, 3 BT.601 525, 4 625, 5 BT.470 M, 6 film, 7 XYZ, 8 DCI-P3, 9 EBU 3213), the content's
    /// peak and the target's (cd/m²).
    pub tone: [f32; 4],
    /// SDR white (cd/m²), the target is HDR (1) or not (0), HLG's nominal peak (cd/m²), a linear frame's scale.
    pub extra: [f32; 4],
}

impl VideoPassUniforms {
    /// Its members' names in the shader, in order.
    pub const FIELDS: [&'static str; 8] = ["toClip", "map", "rowR", "rowG", "rowB", "chroma", "tone", "extra"];

    /// Its floats, in the shader's order.
    pub fn floats(&self) -> [f32; 32] {
        let mut out = [0.0; 32];
        let all =
            [self.to_clip, self.map, self.rows[0], self.rows[1], self.rows[2], self.chroma, self.tone, self.extra];
        for (i, v) in all.into_iter().enumerate() {
            out[i * 4..i * 4 + 4].copy_from_slice(&v);
        }
        out
    }
}

impl GpuData for VideoPassUniforms {
    const SIZE: usize = 128;
    fn write_to(&self, out: &mut Vec<u8>) {
        for v in self.floats() {
            out.extend_from_slice(&v.to_ne_bytes());
        }
    }
}

/// A bitmap that shows decoded frames ([`ImageBitmap`]'s video, as kompoz-video adds it).
pub trait VideoBitmap {
    /// It now holds `frame`, a decoder's frame the GPU renderer converts (its buffer imported where it is, its YCbCr
    /// turned into RGB there) — the frame's pixels never in the app's memory — as a new version whose pixels only
    /// the renderer has (read back when they are read). The renderer converts the frame when it next draws the
    /// bitmap, at the bitmap's size; a renderer that can't import its buffer draws nothing of it. Only an Argb8888
    /// bitmap takes it (false otherwise, nothing changed).
    fn show_video_frame(&self, frame: Arc<GpuVideoFrame>) -> bool;

    /// The frame [`show_video_frame`](VideoBitmap::show_video_frame) gave it, while it holds it (none once its pixels
    /// are replaced, stored or drawn into).
    fn video_frame(&self) -> Option<Arc<GpuVideoFrame>>;
}

impl VideoBitmap for ImageBitmap {
    fn show_video_frame(&self, frame: Arc<GpuVideoFrame>) -> bool {
        register();
        self.show_content(frame)
    }

    fn video_frame(&self) -> Option<Arc<GpuVideoFrame>> {
        self.content()?.downcast::<GpuVideoFrame>().ok()
    }
}

/// The renderer's plug-in for decoded frames registered (once; done as a frame is first shown).
pub fn register() {
    static ONCE: Once = Once::new();
    ONCE.call_once(|| register_content_drawer::<GpuVideoFrame>(&VideoDrawer));
}

/// The plug-in.
struct VideoDrawer;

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
pub fn convert_uniforms(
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

/// The plug-in's state on one renderer.
#[derive(Default)]
struct VideoState {
    /// The pipelines, by the target's format and the sampler YCbCr conversion.
    convert: HashMap<(Format, Option<u64>), Pipeline>,
    /// The planes software decoders' frames are uploaded into, by bitmap (reused while their sizes stay).
    planes: HashMap<u64, Vec<Texture>>,
    /// (stage 17 V8) The LUT atlases, by the LUT's id, and the LUT each bitmap's texture was made with.
    luts: HashMap<u64, Texture>,
    bitmap_luts: HashMap<u64, u64>,
    /// The target each bitmap's HDR texture was made for (a paused video's made again as the display's range changes).
    bitmap_targets: HashMap<u64, VideoTarget>,
    /// (stage 17 V9) A page's video frames through a colour transform, by bitmap: the texture the LUT pass wrote
    /// from the browser's copy, the frame version and the LUT it was made of.
    web_graded: HashMap<u64, (Texture, u64, u64)>,
}

impl ContentState for VideoState {
    fn forget(&mut self, alive: &dyn Fn(u64) -> bool, retire: &mut dyn FnMut(Texture)) {
        self.planes.retain(|id, _| alive(*id));
        self.bitmap_luts.retain(|id, _| alive(*id));
        self.bitmap_targets.retain(|id, _| alive(*id));
        let gone: Vec<u64> = self.web_graded.keys().copied().filter(|id| !alive(*id)).collect();
        for id in gone {
            if let Some((t, _, _)) = self.web_graded.remove(&id) {
                retire(t);
            }
        }
        let mut used: Vec<u64> = self.bitmap_luts.values().copied().collect();
        used.extend(self.web_graded.values().map(|g| g.2));
        let gone: Vec<u64> = self.luts.keys().copied().filter(|id| !used.contains(id)).collect();
        for id in gone {
            if let Some(t) = self.luts.remove(&id) {
                retire(t);
            }
        }
    }

    fn as_any_mut(&mut self) -> &mut dyn Any {
        self
    }
}

/// A conversion pass: the planes it samples (1 to 3), its uniforms, its pipeline, and what it keeps until the GPU
/// is done.
struct ConvertPass {
    pipeline: PipelineId,
    planes: Vec<TextureId>,
    uniforms: VideoPassUniforms,
    /// The sampler YCbCr conversion its plane is sampled through (an Android decoder's buffer), if any.
    ycbcr: Option<u64>,
    /// (stage 17 V8) The colour transform's LUT atlas it samples (the white texel without one).
    lut: TextureId,
    white: TextureId,
    keep: Arc<GpuVideoFrame>,
}

impl ConvertPass {
    /// Runs it into `target` (recorded on `device`).
    fn run(self, device: &mut dyn Device, target: TextureId) {
        let (w, h) = (target.width(), target.height());
        let rect = [0.0f32, 0.0, w as f32, h as f32];
        let instance: Vec<u8> = rect.iter().flat_map(|v| v.to_ne_bytes()).collect();
        let buffer = device.write_frame_data(&instance, 16);
        let mut uniforms = self.uniforms;
        uniforms.to_clip = to_clip(w as f32, h as f32, device.clip_y_down());
        let bytes: Vec<u8> = uniforms.floats().iter().flat_map(|v| v.to_ne_bytes()).collect();
        // (Bilinear: the frame is scaled to the size it is shown at.)
        let sampler = Sampler { filter: Filter::Linear, ..Sampler::default() };
        // (what the pass samples, made readable for it: the planes and the LUT's atlas)
        let mut sampled = self.planes.clone();
        sampled.push(self.lut);
        device.begin_pass(target, Some(ClearColor::TRANSPARENT), &sampled, None);
        device.set_pipeline(self.pipeline);
        device.set_uniforms(&bytes);
        for slot in 0..3 {
            // (Planes a format hasn't: its first bound again, unread — a YCbCr conversion's texture only where its
            // immutable sampler is: the white texel elsewhere.)
            let unread = if self.ycbcr.is_some() { self.white } else { self.planes[0] };
            let plane = self.planes.get(slot).copied().unwrap_or(unread);
            device.set_texture(slot, plane, sampler);
        }
        // (the LUT's atlas, linearly filtered; the white texel, unread, without one)
        device.set_texture(3, self.lut, Sampler { filter: Filter::Linear, ..Sampler::default() });
        device.set_scissor(IRect::new(0, 0, w, h));
        device.draw(buffer, QUAD_VERTICES, 1);
        device.end_pass();
        device.keep_until_done(Box::new(self.keep));
    }
}

impl ContentDrawer for VideoDrawer {
    fn texture(&self, cx: &mut ContentContext<'_>, content: &Content) -> Option<TextureId> {
        let frame = content.clone().downcast::<GpuVideoFrame>().ok()?;
        let id = cx.bitmap().id();
        let target = cx.target();
        // (HDR content the window shows while the bitmap holds it)
        cx.set_hdr(frame.is_hdr().then_some(frame.color.hdr));
        if let VideoBuffer::Web { source } = frame.buffer {
            // (the browser's copy of an HDR element into half floats keeps what is past SDR white, for an HDR
            // canvas)
            let hdr = frame.is_hdr() && target.hdr;
            let copied = cx.copy_external_image(source, hdr)?;
            // (stage 17 V9) A colour transform: the browser's copy (the element's RGB) through video.slang's LUT
            // stage into a texture of the bitmap's own, as every engine's frames go.
            return match frame.lut() {
                Some(lut) if !hdr => graded_web_texture(cx, &frame, copied, &lut).or(Some(copied)),
                _ => Some(copied),
            };
        }
        let out_hdr = frame.is_hdr() && target.hdr;
        let format = if out_hdr { Format::Rgba16f } else { Format::Rgba8 };
        let lut = frame.lut();
        let lut_id = lut.as_ref().map_or(0, |l| l.id);
        let version = cx.version();
        if let Some((texture, kept)) = cx.kept_texture(format)
            && kept == version
        {
            let state = cx.state::<VideoState>();
            if state.bitmap_luts.get(&id).copied().unwrap_or(0) == lut_id
                && (!out_hdr || state.bitmap_targets.get(&id) == Some(&target))
            {
                return Some(texture);
            }
        }
        let lut_texture = match &lut {
            Some(l) => Some(lut_texture(cx, l)?),
            None => None,
        };
        {
            let state = cx.state::<VideoState>();
            state.bitmap_luts.insert(id, lut_id);
            state.bitmap_targets.insert(id, target);
        }
        let (planes, swapped) = video_planes(cx, id, &frame)?;
        let texture = cx.keep_texture(format)?;
        let plane0 = (planes[0].width(), planes[0].height());
        let ycbcr = cx.device().sampler_conversion(planes[0]);
        let uniforms = convert_uniforms(&frame, plane0, target, out_hdr, swapped, ycbcr.is_some());
        let pipeline = convert_pipeline(cx, format, ycbcr)?;
        let pass = ConvertPass {
            pipeline,
            planes,
            uniforms,
            ycbcr,
            lut: lut_texture.unwrap_or(cx.white()),
            white: cx.white(),
            keep: frame,
        };
        cx.add_pass(texture, Box::new(move |device| pass.run(device, texture)));
        Some(texture)
    }
}

/// The conversion's pipeline into targets of `target`'s format (through the sampler YCbCr conversion `ycbcr`).
fn convert_pipeline(cx: &mut ContentContext<'_>, target: Format, ycbcr: Option<u64>) -> Option<PipelineId> {
    if let Some(p) = cx.state::<VideoState>().convert.get(&(target, ycbcr)) {
        return Some(p.id());
    }
    let mut desc = PipelineDesc::new(&VIDEO_VERTEX, &VIDEO_FRAGMENT);
    desc.instance_attributes = vec![VertexAttribute { location: 0, format: VertexFormat::Float4, offset: 0 }];
    desc.instance_stride = 16;
    desc.textures = 4;
    desc.ycbcr_layout = ycbcr;
    desc.blend = BlendState::OFF;
    desc.target = target;
    let pipeline = cx.device().create_pipeline(&desc)?;
    let id = pipeline.id();
    cx.state::<VideoState>().convert.insert((target, ycbcr), pipeline);
    Some(id)
}

/// (stage 17 V9) A page's frame copied by the browser (`copied`, RGB) converted again by the LUT pass with `lut`,
/// into a texture kept for the bitmap (made again only for a new frame or another LUT).
fn graded_web_texture(
    cx: &mut ContentContext<'_>,
    frame: &Arc<GpuVideoFrame>,
    copied: TextureId,
    lut: &Arc<VideoLut>,
) -> Option<TextureId> {
    let (w, h) = (cx.bitmap().width(), cx.bitmap().height());
    let (id, version) = (cx.bitmap().id(), cx.version());
    if let Some((t, v, l)) = cx.state::<VideoState>().web_graded.get(&id)
        && *v == version
        && *l == lut.id
        && t.width() == w
        && t.height() == h
    {
        return Some(t.id());
    }
    let lut_texture = lut_texture(cx, lut)?;
    let kept = cx.state::<VideoState>().web_graded.get(&id).filter(|(t, _, _)| t.width() == w && t.height() == h);
    let texture = match kept {
        Some((t, _, _)) => t.id(),
        None => {
            let texture =
                cx.device().create_texture(w, h, Format::Rgba8, TextureUsage::SAMPLED | TextureUsage::RENDER_TARGET)?;
            let tid = texture.id();
            if let Some((before, _, _)) = cx.state::<VideoState>().web_graded.insert(id, (texture, version, lut.id)) {
                cx.retire(before);
            }
            tid
        }
    };
    if let Some(entry) = cx.state::<VideoState>().web_graded.get_mut(&id) {
        entry.1 = version;
        entry.2 = lut.id;
    }
    let uniforms = convert_uniforms(frame, (frame.width, frame.height), cx.target(), false, false, false);
    let pipeline = convert_pipeline(cx, Format::Rgba8, None)?;
    let pass = ConvertPass {
        pipeline,
        planes: vec![copied],
        uniforms,
        ycbcr: None,
        lut: lut_texture,
        white: cx.white(),
        keep: frame.clone(),
    };
    cx.add_pass(texture, Box::new(move |device| pass.run(device, texture)));
    Some(texture)
}

/// The frame's planes as textures, and whether B and R come swapped: imported by the device, or a software
/// decoder's uploaded (into textures kept for the bitmap `bitmap` while the sizes stay); (stage 20) a frame in CUDA's
/// memory copied by CUDA into the device's images, else read back and uploaded.
fn video_planes(cx: &mut ContentContext<'_>, bitmap: u64, frame: &GpuVideoFrame) -> Option<(Vec<TextureId>, bool)> {
    let downloaded;
    let (data, planes) = match &frame.buffer {
        VideoBuffer::Planes { data, planes } => (data, planes),
        buffer => {
            let image = kompoz_graphics::external::ExternalImage {
                width: frame.width,
                height: frame.height,
                format: frame.format,
                buffer,
                buffer_id: frame.buffer_id,
            };
            let device = cx.device();
            if let Some(planes) = device.import_external(&image) {
                // (a sampler YCbCr conversion's texture is all of a frame's planes)
                let whole = planes.len() >= frame.format.planes() || device.sampler_conversion(planes[0]).is_some();
                return whole.then_some((planes, false));
            }
            let VideoBuffer::Cuda { frame: cuda } = buffer else {
                // (the engine told: it gives its frames another way from now on)
                crate::report_import_failure();
                return None;
            };
            // (a device that takes no CUDA frames, or not this one's GPU's: its planes read back, uploaded)
            downloaded = cuda.download()?;
            (&downloaded.0, &downloaded.1)
        }
    };
    let data: &[u8] = (**data).as_ref();
    if !frame.layout_fits(data, planes) {
        return None;
    }
    let (wanted, swapped) = plane_formats(frame.format);
    // (16-bit planes where the device has no 16-bit normalized textures — WebGPU's core —: half floats, each value
    // converted as it is uploaded; luma alone, chroma's two in an RGBA one.)
    let formats: Vec<Format> = wanted
        .iter()
        .map(|&f| match f {
            Format::R16 if !cx.device().supports_format(f) => Format::R16f,
            Format::Rg16 if !cx.device().supports_format(f) => Format::Rgba16f,
            f => f,
        })
        .collect();
    let sizes: Vec<(i32, i32)> =
        (0..formats.len()).map(|i| frame.format.plane_size(i, frame.width, frame.height)).collect();
    let fits = cx.state::<VideoState>().planes.get(&bitmap).is_some_and(|kept| {
        kept.len() == formats.len()
            && kept
                .iter()
                .zip(formats.iter().zip(&sizes))
                .all(|(t, (&f, &(w, h)))| t.format() == f && t.width() == w && t.height() == h)
    });
    if !fits {
        let mut made = Vec::new();
        for (&f, &(w, h)) in formats.iter().zip(&sizes) {
            made.push(cx.device().create_texture(w, h, f, TextureUsage::SAMPLED)?);
        }
        cx.state::<VideoState>().planes.insert(bitmap, made);
    }
    let ids: Vec<TextureId> = cx.state::<VideoState>().planes[&bitmap].iter().map(Texture::id).collect();
    let device = cx.device();
    for (i, (&id, &PlaneLayout { offset, stride })) in ids.iter().zip(planes).enumerate() {
        let (w, h) = sizes[i];
        if formats[i] == wanted[i] {
            device.upload(id, IRect::new(0, 0, w, h), &data[offset..], stride);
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
                    halves.extend_from_slice(&cpu::to_half(v).to_ne_bytes());
                }
            }
        }
        device.upload(id, IRect::new(0, 0, w, h), &halves, w as usize * out_channels * 2);
    }
    Some((ids, swapped))
}

/// The atlas of `lut` (its N blue slices side by side: N² × N half floats), made once per LUT.
fn lut_texture(cx: &mut ContentContext<'_>, lut: &VideoLut) -> Option<TextureId> {
    if let Some(t) = cx.state::<VideoState>().luts.get(&lut.id) {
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
                    halves.extend_from_slice(&cpu::to_half(x).to_ne_bytes());
                }
            }
        }
    }
    let (w, h) = ((n * n) as i32, n as i32);
    let texture = cx.device().create_texture(w, h, Format::Rgba16f, TextureUsage::SAMPLED)?;
    cx.device().upload(texture.id(), IRect::new(0, 0, w, h), &halves, w as usize * 8);
    let id = texture.id();
    // (a few transforms at most are about: old ones go once no bitmap uses them — ContentState::forget)
    cx.state::<VideoState>().luts.insert(lut.id, texture);
    Some(id)
}
