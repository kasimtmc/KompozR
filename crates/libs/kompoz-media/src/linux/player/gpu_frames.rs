//! Frames for the GPU (stage 17 V7): the caps asked for (dma-bufs, VA-API's render node; stage 20: CUDA's memory,
//! cuda.rs), the buffers held while a frame is drawn, their planes, colorimetry and HDR metadata, and the orientation
//! tag.

use super::*;

/// `GstMemory` (gstreamer's ABI: stable within 1.x): what is read of it — where its bytes start in what it was
/// allocated from (a dmabuf's offset).
#[repr(C)]
pub(super) struct Memory {
    mini: MiniObject,
    allocator: Ptr,
    parent: Ptr,
    maxsize: usize,
    align: usize,
    offset: usize,
    pub(super) size: usize,
}

/// `GstVideoMeta` (gst-plugins-base's ABI): a video buffer's planes, where they are in it and their rows' strides.
#[repr(C)]
struct VideoMeta {
    meta_flags: c_uint,
    meta_info: Ptr,
    buffer: Ptr,
    flags: c_uint,
    format: c_uint,
    id: c_int,
    width: c_uint,
    height: c_uint,
    n_planes: c_uint,
    offset: [usize; 4],
    stride: [c_int; 4],
}

/// `GstVideoColorimetry`.
#[repr(C)]
#[derive(Default)]
pub(super) struct Colorimetry {
    range: c_int,
    pub(super) matrix: c_int,
    pub(super) transfer: c_int,
    pub(super) primaries: c_int,
}

/// `GstVideoMasteringDisplayInfo`: chromaticities in 0.00002 steps, luminances in 0.0001 cd/m².
#[repr(C)]
#[derive(Default)]
pub(super) struct MasteringDisplayInfo {
    pub(super) primaries: [[u16; 2]; 3],
    pub(super) white_point: [u16; 2],
    pub(super) max_luminance: u32,
    pub(super) min_luminance: u32,
}

/// `GstVideoContentLightLevel`, cd/m².
#[repr(C)]
#[derive(Default)]
pub(super) struct ContentLightLevel {
    pub(super) max_content_light_level: u16,
    pub(super) max_frame_average_light_level: u16,
}

/// GStreamer's raw video formats the GPU takes as they are (the app sink's caps after the dmabufs'): YCbCr 4:2:0
/// in two or three planes at 8 to 16 bits, (stage 18) 4:2:2 and 4:4:4 in three at 8, 10 and 12 bits, planar G'B'R'
/// (as 4:4:4 of the identity matrix, full range), grey at 8, 10 and 16 bits, and RGB. Others are converted by
/// `videoconvert` into one of these (on the CPU: the decoders that give them are software ones). KompozR's own
/// decoders' 4:4:0 and 12-bit grey come as Y444 and GRAY16_LE, their meta saying their layout.
pub(super) const GPU_FORMATS: &[(&str, VideoPixelFormat)] = &[
    ("NV12", VideoPixelFormat::Nv12),
    ("P010_10LE", VideoPixelFormat::P010),
    ("P012_LE", VideoPixelFormat::P012),
    ("P016_LE", VideoPixelFormat::P016),
    ("I420", VideoPixelFormat::I420),
    ("YV12", VideoPixelFormat::I420),
    ("I420_10LE", VideoPixelFormat::I010),
    ("I420_12LE", VideoPixelFormat::I012),
    ("Y42B", VideoPixelFormat::I422),
    ("I422_10LE", VideoPixelFormat::I210),
    ("I422_12LE", VideoPixelFormat::I212),
    ("Y444", VideoPixelFormat::I444),
    ("Y444_10LE", VideoPixelFormat::I410),
    ("Y444_12LE", VideoPixelFormat::I412),
    ("GBR", VideoPixelFormat::I444),
    ("GBR_10LE", VideoPixelFormat::I410),
    ("GBR_12LE", VideoPixelFormat::I412),
    ("GRAY8", VideoPixelFormat::Gray8),
    ("GRAY10_LE16", VideoPixelFormat::Gray10),
    ("GRAY16_LE", VideoPixelFormat::Gray16),
    ("BGRA", VideoPixelFormat::Bgra8),
    ("RGBA", VideoPixelFormat::Rgba8),
];

/// The app sink's caps: the dmabufs the renderer's GPU imports — where the VA-API decoders are on that GPU (a buffer
/// of another GPU's isn't read where it is: some drivers can't read it at all) —, then frames in memory in
/// [`GPU_FORMATS`].
pub(super) fn frame_caps(f: &Functions) -> CString {
    let imports = kompoz_video::video_imports();
    let mut caps = String::new();
    if !imports.dmabuf_formats.is_empty()
        && imports.drm_render_node.is_some()
        && va_render_node(f) == imports.drm_render_node
    {
        let formats: Vec<String> = imports
            .dmabuf_formats
            .iter()
            .map(|&(code, modifier)| {
                let name: String = code.to_le_bytes().iter().map(|&b| b as char).collect();
                format!("{name}:0x{modifier:016x}")
            })
            .collect();
        caps.push_str(&format!(
            "video/x-raw(memory:DMABuf), format=(string)DMA_DRM, drm-format=(string){{ {} }}; ",
            formats.join(", ")
        ));
        prefer_va_decoders(f);
    }
    // (stage 20) NVIDIA's decoders' frames in CUDA's memory, where the renderer's GPU takes them so
    if let Some(cuda) = cuda::cuda_caps() {
        caps.push_str(&cuda);
        caps.push_str("; ");
    }
    let names: Vec<&str> = GPU_FORMATS.iter().map(|(n, _)| *n).collect();
    caps.push_str(&format!("video/x-raw, format=(string){{ {} }}", names.join(", ")));
    media_log(|| format!("video caps: {caps}"));
    CString::new(caps).unwrap_or_default()
}

/// (stage 20) The VA-API decoders ranked above NVIDIA's where they are the renderer's GPU's (the dmabufs it imports):
/// GStreamer ranks both primary + 1, and NVIDIA's came first by name — a laptop drawing on its integrated GPU had its
/// NVIDIA GPU woken to decode, each frame copied out of it and uploaded again, where the integrated GPU's decoder
/// gives frames the renderer takes where they are. A codec the VA-API driver doesn't decode still goes to NVIDIA's
/// (above the software ones). Once per process; a decoder whose rank isn't GStreamer's own (`GST_PLUGIN_FEATURE_RANK`)
/// is left as it is.
fn prefer_va_decoders(f: &Functions) {
    static DONE: OnceLock<()> = OnceLock::new();
    DONE.get_or_init(|| {
        const PRIMARY_1: c_uint = 256 + 1;
        let mut raised = Vec::new();
        for name in [
            c"vah264dec",
            c"vah265dec",
            c"vah266dec",
            c"vavp8dec",
            c"vavp9dec",
            c"vaav1dec",
            c"vampeg2dec",
            c"vavc1dec",
            c"vajpegdec",
        ] {
            // SAFETY: a registry lookup by name; the factory's rank read and set, the reference let go of.
            unsafe {
                let factory = (f.gst_element_factory_find)(name.as_ptr());
                if factory.is_null() {
                    continue;
                }
                if (f.gst_plugin_feature_get_rank)(factory) == PRIMARY_1 {
                    (f.gst_plugin_feature_set_rank)(factory, PRIMARY_1 + 1);
                    raised.push(name.to_string_lossy());
                }
                (f.gst_object_unref)(factory);
            }
        }
        media_log(|| format!("the renderer's GPU's VA-API decoders first: {}", raised.join(", ")));
    });
}

/// The DRM render node (major, minor) of the VA-API decoders playbin3 picks (the default VA device's: its elements
/// rank above other devices'), if GStreamer has them.
fn va_render_node(f: &Functions) -> Option<(i64, i64)> {
    static NODE: OnceLock<Option<(i64, i64)>> = OnceLock::new();
    *NODE.get_or_init(|| {
        for name in [c"vah264dec", c"vah265dec", c"vavp9dec", c"vaav1dec"] {
            // SAFETY: an element made by name (floating: sunk, then unreferenced), its string property read and
            // freed.
            let path = unsafe {
                let element = (f.gst_element_factory_make)(name.as_ptr(), std::ptr::null());
                if element.is_null() {
                    continue;
                }
                (f.gst_object_ref_sink)(element);
                let mut path: *mut c_char = std::ptr::null_mut();
                if has_property(f, element, c"device-path") {
                    (f.g_object_get)(element, c"device-path".as_ptr(), &mut path, std::ptr::null::<c_char>());
                }
                (f.gst_object_unref)(element);
                take_string(f, path)
            };
            let Some(path) = path else { continue };
            use std::os::unix::fs::MetadataExt;
            let rdev = std::fs::metadata(&path).ok()?.rdev();
            // (glibc's gnu_dev_major / gnu_dev_minor.)
            let major = ((rdev >> 8) & 0xfff) | ((rdev >> 32) & !0xfff);
            let minor = (rdev & 0xff) | ((rdev >> 12) & !0xff);
            return Some((major as i64, minor as i64));
        }
        None
    })
}

/// A dmabuf format said as GStreamer's `drm-format` (`NV12:0x0100000000000002`, or `NV12` for linear): its fourcc,
/// modifier and pixel format.
fn parse_drm_format(s: &str) -> Option<(u32, u64, VideoPixelFormat)> {
    let (name, modifier) = s.split_once(':').unwrap_or((s, "0x0"));
    let bytes = name.as_bytes();
    if bytes.len() != 4 {
        return None;
    }
    let code = u32::from_le_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]);
    let modifier = u64::from_str_radix(modifier.trim_start_matches("0x"), 16).ok()?;
    let format = [
        VideoPixelFormat::Nv12,
        VideoPixelFormat::P010,
        VideoPixelFormat::P012,
        VideoPixelFormat::P016,
        VideoPixelFormat::I420,
        VideoPixelFormat::Bgra8,
        VideoPixelFormat::Rgba8,
        VideoPixelFormat::Rgb10a2,
    ]
    .into_iter()
    .find(|&f| drm::fits(code, f))?;
    Some((code, modifier, format))
}

/// GStreamer's chroma site (`chroma-site` in caps: `mpeg2`, `jpeg`, `cosited`, `v-cosited`, `h-cosited`, or flags
/// joined with `+`) as a siting.
pub(super) fn chroma_siting(site: Option<&str>) -> Option<ChromaSiting> {
    let site = site?;
    let has = |flag: &str| site.split('+').any(|s| s == flag);
    Some(match site {
        "jpeg" => ChromaSiting::CENTER,
        "mpeg2" => ChromaSiting::LEFT,
        "cosited" | "dv" => ChromaSiting::TOP_LEFT,
        _ => ChromaSiting { horizontal_center: !has("h-cosited"), vertical_top: has("v-cosited") },
    })
}

/// What says how a frame's values are colors, from its caps (GStreamer's colorimetry as H.273's code points, the
/// chroma site, the HDR static metadata), the picture `height` for what the stream leaves unsaid.
///
/// # Safety
/// `caps` is a live `GstCaps`, `st` its first structure.
pub(super) unsafe fn caps_color(f: &Functions, caps: Ptr, st: Ptr, height: i32) -> VideoColor {
    // SAFETY: the caller's caps and structure; strings borrowed from the structure, structs written by GStreamer.
    unsafe {
        let mut color = VideoColor::from_h273(2, 2, 2, false, height);
        let colorimetry = (f.gst_structure_get_string)(st, c"colorimetry".as_ptr());
        let mut c = Colorimetry::default();
        if !colorimetry.is_null() && (f.gst_video_colorimetry_from_string)(&mut c, colorimetry) != 0 {
            let primaries = (f.gst_video_color_primaries_to_iso)(c.primaries) as u8;
            let transfer = (f.gst_video_transfer_function_to_iso)(c.transfer) as u8;
            let matrix = (f.gst_video_color_matrix_to_iso)(c.matrix) as u8;
            // (GST_VIDEO_COLOR_RANGE_0_255 = 1.)
            color = VideoColor::from_h273(primaries, transfer, matrix, c.range == 1, height);
        }
        let site = (f.gst_structure_get_string)(st, c"chroma-site".as_ptr());
        let site = (!site.is_null()).then(|| CStr::from_ptr(site).to_str().unwrap_or_default());
        if let Some(siting) = chroma_siting(site) {
            color.chroma_siting = siting;
        }
        let mut mastering = MasteringDisplayInfo::default();
        let mut light = ContentLightLevel::default();
        let has_mastering = (f.gst_video_mastering_display_info_from_caps)(&mut mastering, caps) != 0;
        let has_light = (f.gst_video_content_light_level_from_caps)(&mut light, caps) != 0;
        if has_mastering || has_light {
            let xy = |v: [u16; 2]| (v[0] as f32 * 0.00002, v[1] as f32 * 0.00002);
            color.hdr = Some(HdrMetadata {
                // (GStreamer keeps them as the stream does: red, green, blue.)
                red: xy(mastering.primaries[0]),
                green: xy(mastering.primaries[1]),
                blue: xy(mastering.primaries[2]),
                white: xy(mastering.white_point),
                max_mastering_luminance: mastering.max_luminance as f32 * 0.0001,
                min_mastering_luminance: mastering.min_luminance as f32 * 0.0001,
                max_content_light_level: light.max_content_light_level as f32,
                max_frame_average_light_level: light.max_frame_average_light_level as f32,
            });
        }
        color
    }
}

/// A buffer held for a frame: referenced while the frame lives (given back to its pool — the decoder's — when it is
/// dropped), and mapped for reading when its planes are in memory.
pub(super) struct HeldBuffer {
    f: &'static Functions,
    pub(super) buffer: *mut Buffer,
    map: Option<MapInfo>,
}

// SAFETY: a GstBuffer reference (GStreamer's mini objects are refcounted atomically: let go of from any thread) and
// its read-only mapping, nothing of it written.
unsafe impl Send for HeldBuffer {}
// SAFETY: as above: read only.
unsafe impl Sync for HeldBuffer {}

impl HeldBuffer {
    /// Where its mapping starts (CUDA's device pointer for a `GST_MAP_CUDA` one); 0 unmapped.
    pub(super) fn mapped_at(&self) -> u64 {
        self.map.as_ref().map_or(0, |m| m.data as u64)
    }
}

impl AsRef<[u8]> for HeldBuffer {
    fn as_ref(&self) -> &[u8] {
        match &self.map {
            // SAFETY: the mapping's `size` bytes, readable while it is mapped (until drop).
            Some(map) => unsafe { std::slice::from_raw_parts(map.data, map.size) },
            None => &[],
        }
    }
}

impl Drop for HeldBuffer {
    fn drop(&mut self) {
        // SAFETY: mapped and referenced by `hold`, unmapped and let go of once.
        unsafe {
            if let Some(map) = &mut self.map {
                (self.f.gst_buffer_unmap)(self.buffer, map);
            }
            (self.f.gst_mini_object_unref)(self.buffer as Ptr);
        }
    }
}

impl HeldBuffer {
    /// `buffer` referenced (and mapped for reading if `map`); none if it can't be mapped.
    ///
    /// # Safety
    /// `buffer` is a live `GstBuffer`.
    unsafe fn hold(f: &'static Functions, buffer: *mut Buffer, map: bool) -> Option<HeldBuffer> {
        // SAFETY: the caller's.
        unsafe { HeldBuffer::hold_mapped(f, buffer, map.then_some(MAP_READ)) }
    }

    /// `buffer` referenced, and mapped with `flags` if some (stage 20: `GST_MAP_CUDA` with them gives CUDA's device
    /// pointer as the data); none if it can't be mapped so.
    ///
    /// # Safety
    /// `buffer` is a live `GstBuffer`.
    pub(super) unsafe fn hold_mapped(
        f: &'static Functions,
        buffer: *mut Buffer,
        flags: Option<c_uint>,
    ) -> Option<HeldBuffer> {
        // SAFETY: the caller's buffer, referenced here (let go of by drop).
        unsafe {
            (f.gst_mini_object_ref)(buffer as Ptr);
            let mut held = HeldBuffer { f, buffer, map: None };
            if let Some(flags) = flags {
                let mut info = MapInfo {
                    memory: std::ptr::null_mut(),
                    flags: 0,
                    data: std::ptr::null_mut(),
                    size: 0,
                    maxsize: 0,
                    user_data: [std::ptr::null_mut(); 4],
                    reserved: [std::ptr::null_mut(); 4],
                };
                if (f.gst_buffer_map)(buffer, &mut info, flags) == 0 {
                    return None; // (dropped: let go of)
                }
                held.map = Some(info);
            }
            Some(held)
        }
    }
}

/// GStreamer's default layout of a frame in memory without a video meta (gst_video_info_set_format's: rows padded
/// to 4 bytes, planes one after the other): each plane's offset and stride.
pub(super) fn default_planes(format: VideoPixelFormat, width: i32, height: i32) -> Vec<PlaneLayout> {
    let up4 = |n: usize| n.div_ceil(4) * 4;
    let (w, h) = (width as usize, height as usize);
    let s = format.sample_bytes();
    let (sx, sy) = format.chroma_shift();
    // (4:2:0's planes start after rows rounded up to even, and 4:2:2's of 10 and 12 bits: their chroma rows too)
    let deep_422 = matches!(format, VideoPixelFormat::I210 | VideoPixelFormat::I212);
    let rows = if sy == 1 || deep_422 { h.div_ceil(2) * 2 } else { h };
    let chroma_rows = if deep_422 { rows } else { h.div_ceil(1 << sy) };
    match format.planes() {
        2 => {
            let stride = up4(w * s);
            vec![PlaneLayout { offset: 0, stride }, PlaneLayout { offset: stride * rows, stride }]
        }
        3 => {
            let y = up4(w * s);
            let c = up4(w.div_ceil(1 << sx) * s);
            let first = y * rows;
            vec![
                PlaneLayout { offset: 0, stride: y },
                PlaneLayout { offset: first, stride: c },
                PlaneLayout { offset: first + c * chroma_rows, stride: c },
            ]
        }
        _ if format.is_ycbcr() => vec![PlaneLayout { offset: 0, stride: up4(w * s) }],
        _ => vec![PlaneLayout { offset: 0, stride: w * s }],
    }
}

/// (stage 18) waylandsink's `rotate-method` (`GstVideoOrientationMethod`) turning a picture as [`orientation_of`]
/// says (quarter turns clockwise, mirrored left to right first) — set as the tags say rather than `auto`: waylandsink
/// let the tag's turn go at a seek's flush (a looping video's first frame after each wrap shown on its side).
pub(super) fn rotate_method((turns, mirrored): (i32, bool)) -> c_int {
    match (turns.rem_euclid(4), mirrored) {
        (0, false) => 0, // identity
        (1, false) => 1, // 90r
        (2, false) => 2, // 180
        (3, false) => 3, // 90l
        (0, true) => 4,  // horiz
        (1, true) => 7,  // ur-ll: mirrored, then a quarter clockwise
        (2, true) => 5,  // vert
        _ => 6,          // ul-lr: mirrored, then three quarters
    }
}

/// How a stream's `image-orientation` tag turns its picture: quarter turns clockwise, and mirrored (left to right,
/// before turning).
pub(super) fn orientation_of(tag: &str) -> (i32, bool) {
    match tag {
        "rotate-90" => (1, false),
        "rotate-180" => (2, false),
        "rotate-270" => (3, false),
        "flip-rotate-0" => (0, true),
        "flip-rotate-90" => (1, true),
        "flip-rotate-180" => (2, true),
        "flip-rotate-270" => (3, true),
        _ => (0, false),
    }
}

impl Shared {
    /// The frame a sample holds, for the GPU (see [`sample_frame`]), turned as the stream's orientation tag says.
    pub(super) fn gpu_frame(&self, buffer: *mut Buffer, caps: Ptr, w: i32, h: i32) -> Option<GpuVideoFrame> {
        let orientation = orientation_of(&lock(&self.state).orientation);
        // SAFETY: the sample's buffer and caps, alive while it is (the caller's).
        unsafe { sample_frame(self.f(), buffer, caps, w, h, orientation) }
    }
}

/// The frame a sample holds, for the GPU: its dmabuf where the decoder gave one (imported by the renderer where it
/// is), else its planes in memory (the buffer mapped, uploaded by the renderer); the buffer held until the renderer
/// is done with it. `(w, h)`: the caps' size; `(orientation, mirrored)`: its turn ([`orientation_of`]). (stage 20:
/// the player's and the exports' decoders')
///
/// # Safety
/// `buffer` and `caps` are a live sample's.
pub(super) unsafe fn sample_frame(
    f: &'static Functions,
    buffer: *mut Buffer,
    caps: Ptr,
    w: i32,
    h: i32,
    (orientation, mirrored): (i32, bool),
) -> Option<GpuVideoFrame> {
    // SAFETY: the sample's buffer and caps (alive while it is), their structure, memories and meta read.
    unsafe {
        let st = (f.gst_caps_get_structure)(caps, 0);
        let format = (f.gst_structure_get_string)(st, c"format".as_ptr());
        if format.is_null() {
            return None;
        }
        let format = CStr::from_ptr(format).to_str().ok()?;
        let color = caps_color(f, caps, st, h);
        let meta = (f.gst_buffer_get_video_meta)(buffer) as *const VideoMeta;
        let mut frame = if format == "DMA_DRM" {
            let drm_format = (f.gst_structure_get_string)(st, c"drm-format".as_ptr());
            if drm_format.is_null() || meta.is_null() {
                return None;
            }
            let (code, modifier, pixel) = parse_drm_format(CStr::from_ptr(drm_format).to_str().ok()?)?;
            let n = ((*meta).n_planes as usize).min(4);
            let mut planes = Vec::new();
            for i in 0..n {
                let (mut index, mut length, mut skip) = (0u32, 0u32, 0usize);
                if (f.gst_buffer_find_memory)(buffer, (*meta).offset[i], 1, &mut index, &mut length, &mut skip) == 0 {
                    return None;
                }
                let memory = (f.gst_buffer_peek_memory)(buffer, index);
                if memory.is_null() || (f.gst_is_dmabuf_memory)(memory) == 0 {
                    return None;
                }
                let fd = (f.gst_dmabuf_memory_get_fd)(memory);
                let offset = (*(memory as *const Memory)).offset + skip;
                planes.push(DmaBufPlane { fd, offset: offset as u64, stride: (*meta).stride[i] as u64 });
            }
            let held = HeldBuffer::hold(f, buffer, false)?;
            GpuVideoFrame::new(
                w,
                h,
                pixel,
                color,
                VideoBuffer::DmaBuf { planes, fourcc: code, modifier },
                Some(Box::new(move || drop(held))),
            )
        } else {
            let &(name, pixel) = GPU_FORMATS.iter().find(|(n, _)| *n == format)?;
            // (stage 18) KompozR's decoders' frames: their own colours, dynamic metadata and layout (where the
            // caps are still the ones the meta was written for)
            let ours = software_decoder::color_meta(f, buffer).filter(|m| {
                let name = CString::new(name).unwrap_or_default();
                m.caps_format == (f.gst_video_format_from_string)(name.as_ptr())
            });
            let pixel = ours.and_then(|m| m.layout).unwrap_or(pixel);
            let dynamic = ours.and_then(|m| m.dynamic);
            // (stage 18) planar G'B'R': 4:4:4 whose planes are G, B and R, full range
            let color = if let Some(m) = ours {
                m.color
            } else if name.starts_with("GBR") {
                VideoColor {
                    matrix: kompoz_media_engine::YCbCrMatrix::Identity,
                    range: kompoz_media_engine::ColorRange::Full,
                    ..color
                }
            } else {
                color
            };
            let mut planes = if meta.is_null() {
                default_planes(pixel, w, h)
            } else {
                let n = ((*meta).n_planes as usize).min(4);
                (0..n)
                    .map(|i| PlaneLayout { offset: (*meta).offset[i], stride: (*meta).stride[i].max(0) as usize })
                    .collect()
            };
            if name == "YV12" && planes.len() == 3 {
                planes.swap(1, 2); // (Cr before Cb)
            }
            // (stage 20) NVIDIA's decoders' frames in CUDA's memory: handed over where they are
            if let Some(cuda) = cuda::frame_of(f, buffer, pixel, &planes, (w, h)) {
                let mut frame = GpuVideoFrame::new(w, h, pixel, color, VideoBuffer::Cuda { frame: cuda }, None);
                frame.quarter_turns = orientation;
                frame.mirrored = mirrored;
                let shown_w = display_width(w, pixel_aspect_ratio(f, st));
                frame.display_size = if orientation & 1 == 1 { (h, shown_w) } else { (shown_w, h) };
                return Some(frame);
            }
            let held = HeldBuffer::hold(f, buffer, true)?;
            let mut frame =
                GpuVideoFrame::new(w, h, pixel, color, VideoBuffer::Planes { data: Box::new(held), planes }, None);
            if !frame.planes_fit() {
                return None;
            }
            frame.dynamic_hdr = dynamic;
            frame
        };
        frame.quarter_turns = orientation;
        frame.mirrored = mirrored;
        let shown_w = display_width(w, pixel_aspect_ratio(f, st));
        frame.display_size = if orientation & 1 == 1 { (h, shown_w) } else { (shown_w, h) };
        Some(frame)
    }
}
