//! (stage 18) KompozR's own software decoders' frames drawn as they come out of them: kompoz-av1's, kompoz-vpx's
//! and kompoz-theora's, in every layout they give — Y'CbCr 4:2:0, 4:2:2, 4:4:0 and 4:4:4 at 8, 10 and 12 bits, RGB in
//! planes (AV1's identity matrix, VP9's sRGB), luma alone (AV1's monochrome), chroma sited left, at the top left or
//! centred, limited and full range, BT.601, BT.709 and BT.2020, PQ and HLG — handed to the renderer without a copy
//! (kompoz-graphics' `video::software`) and made RGB on the GPU. Each is compared with FFmpeg's own conversion of the
//! same frame to R'G'B' (libswscale: bilinear chroma at the stream's siting, exact rounding; tests/video/make.sh
//! made the streams and those references), shown as it is for SDR BT.709 and through the tone mapping's model for
//! HDR, and with the CPU's model of the renderer (`video::cpu::to_rgba`): within a code or a few of 255 — what the
//! filters' arithmetic differs by.

use crate::harness::Gpu;
use crate::video::{SDR, byte, draw, eetf, hlg_to_scene, pq_to_nits, srgb_encode};
use kompoz_graphics::video::software::{SoftwareFrame, StreamHints};
use kompoz_graphics::video::{GpuVideoFrame, VideoPixelFormat as P, cpu};

#[derive(Clone, Copy, PartialEq, Debug)]
enum Codec {
    Av1,
    Vp9,
    Theora,
}

/// How the reference's R'G'B' is shown: as it is (SDR, BT.709's primaries), or PQ / HLG in BT.2020 tone mapped.
#[derive(Clone, Copy, PartialEq, Debug)]
pub(crate) enum Light {
    Sdr,
    Pq,
    Hlg,
}

struct Stream {
    name: &'static str,
    codec: Codec,
    data: &'static [u8],
    /// FFmpeg's R'G'B' of frame 0: planar G, B, R, 16 bits a sample, little-endian.
    reference: &'static [u8],
    format: P,
    light: Light,
}

macro_rules! stream {
    ($name:literal, $ext:literal, $codec:ident, $format:ident, $light:ident) => {
        Stream {
            name: $name,
            codec: Codec::$codec,
            data: include_bytes!(concat!("../video/", $name, ".", $ext)),
            reference: include_bytes!(concat!("../video/", $name, ".gbr16")),
            format: P::$format,
            light: Light::$light,
        }
    };
}

const STREAMS: &[Stream] = &[
    stream!("av1-420-8", "ivf", Av1, I420, Sdr),
    stream!("av1-420-8-top", "ivf", Av1, I420, Sdr),
    stream!("av1-420-8-601", "ivf", Av1, I420, Sdr),
    stream!("av1-420-10", "ivf", Av1, I010, Sdr),
    stream!("av1-420-12", "ivf", Av1, I012, Sdr),
    stream!("av1-422-8", "ivf", Av1, I422, Sdr),
    stream!("av1-422-10", "ivf", Av1, I210, Sdr),
    stream!("av1-422-12", "ivf", Av1, I212, Sdr),
    stream!("av1-444-8", "ivf", Av1, I444, Sdr),
    stream!("av1-444-10", "ivf", Av1, I410, Sdr),
    stream!("av1-444-12", "ivf", Av1, I412, Sdr),
    stream!("av1-gbr-8", "ivf", Av1, I444, Sdr),
    stream!("av1-gbr-10", "ivf", Av1, I410, Sdr),
    stream!("av1-gbr-12", "ivf", Av1, I412, Sdr),
    stream!("av1-gray-8", "ivf", Av1, Gray8, Sdr),
    stream!("av1-gray-10", "ivf", Av1, Gray10, Sdr),
    stream!("av1-gray-12", "ivf", Av1, Gray12, Sdr),
    stream!("av1-pq-10", "ivf", Av1, I010, Pq),
    stream!("av1-hlg-10", "ivf", Av1, I010, Hlg),
    stream!("vp9-420-8", "ivf", Vp9, I420, Sdr),
    stream!("vp9-420-8-odd", "ivf", Vp9, I420, Sdr),
    stream!("vp9-420-10", "ivf", Vp9, I010, Sdr),
    stream!("vp9-420-12", "ivf", Vp9, I012, Sdr),
    stream!("vp9-422-8", "ivf", Vp9, I422, Sdr),
    stream!("vp9-422-10", "ivf", Vp9, I210, Sdr),
    stream!("vp9-422-12", "ivf", Vp9, I212, Sdr),
    stream!("vp9-440-8", "ivf", Vp9, I440, Sdr),
    stream!("vp9-440-10", "ivf", Vp9, I440_10, Sdr),
    stream!("vp9-440-12", "ivf", Vp9, I440_12, Sdr),
    stream!("vp9-444-8", "ivf", Vp9, I444, Sdr),
    stream!("vp9-444-10", "ivf", Vp9, I410, Sdr),
    stream!("vp9-444-12", "ivf", Vp9, I412, Sdr),
    stream!("vp9-gbr-8", "ivf", Vp9, I444, Sdr),
    stream!("vp9-gbr-10", "ivf", Vp9, I410, Sdr),
    stream!("vp9-gbr-12", "ivf", Vp9, I412, Sdr),
    stream!("theora-420", "ogv", Theora, I420, Sdr),
    stream!("theora-422", "ogv", Theora, I422, Sdr),
    stream!("theora-444", "ogv", Theora, I444, Sdr),
];

/// An IVF file's frames.
fn ivf_frames(data: &[u8]) -> Vec<&[u8]> {
    let mut frames = Vec::new();
    let mut at = u16::from_le_bytes([data[6], data[7]]) as usize;
    while at + 12 <= data.len() {
        let size = u32::from_le_bytes(data[at..at + 4].try_into().unwrap()) as usize;
        frames.push(&data[at + 12..at + 12 + size]);
        at += 12 + size;
    }
    frames
}

/// The stream's first frame, decoded by our decoder and handed over as a GPU video frame with `hints` (what its
/// container would say).
fn first_frame(s: &Stream, hints: &StreamHints) -> Result<GpuVideoFrame, String> {
    let frame = match s.codec {
        Codec::Av1 => {
            let settings = kompoz_av1::Av1DecoderSettings { threads: 1, max_frame_delay: 1, ..Default::default() };
            let mut decoder = kompoz_av1::Av1Decoder::new(settings).map_err(|e| e.to_string())?;
            let mut first = None;
            for (i, unit) in ivf_frames(s.data).into_iter().enumerate() {
                decoder.send_data(unit, i as i64).map_err(|e| e.to_string())?;
                if let Some(f) = decoder.get_picture().map_err(|e| e.to_string())? {
                    first = Some(f);
                    break;
                }
            }
            if first.is_none() {
                decoder.drain();
                first = decoder.get_picture().map_err(|e| e.to_string())?;
            }
            first.ok_or("no frame")?.into_video_frame(hints)
        }
        Codec::Vp9 => {
            let mut decoder = kompoz_vpx::Vp9Decoder::with_threads(1);
            let mut first = None;
            for unit in ivf_frames(s.data) {
                if let Some(f) = decoder.decode(unit).map_err(|e| e.to_string())? {
                    first = Some(f);
                    break;
                }
            }
            first.ok_or("no frame")?.into_video_frame(hints)
        }
        Codec::Theora => {
            let mut ogg = kompoz_theora::ogg::OggReader::new();
            ogg.push(s.data);
            let (serial, headers) = ogg.theora_headers().ok_or("no Theora headers")?;
            let mut decoder =
                kompoz_theora::TheoraDecoder::new(headers.iter().map(|h| &h[..])).map_err(|e| e.to_string())?;
            let packet =
                std::iter::from_fn(|| ogg.next_packet()).find(|p| p.serial == serial).ok_or("no frame packet")?;
            decoder.decode(&packet.data).map_err(|e| e.to_string())?.into_video_frame(hints)
        }
    };
    frame.ok_or_else(|| "not a GPU video frame".to_string())
}

/// What an R'G'B' pixel of the reference (0..1) is shown as on an SDR target: as it is, or PQ / HLG in BT.2020 made
/// light, BT.709's primaries, tone mapped under SDR white (BT.2390's EETF from 1000 cd/m²: neither stream says its
/// peak; HLG's OOTF at its nominal 1000) and sRGB-encoded — video.slang's steps, as tests/gpu/video.rs models them.
pub(crate) fn shown(rgb: [f64; 3], light: Light) -> [u8; 3] {
    let white = SDR.sdr_white_nits as f64;
    let linear = match light {
        Light::Sdr => return rgb.map(byte),
        Light::Pq => rgb.map(|v| pq_to_nits(v) / white),
        Light::Hlg => {
            let scene = rgb.map(hlg_to_scene);
            let ys = 0.2627 * scene[0] + 0.6780 * scene[1] + 0.0593 * scene[2];
            let k = 1000.0 * ys.max(1e-6).powf(0.2) / white;
            scene.map(|v| v * k)
        }
    };
    let to709 =
        [[1.660491, -0.5876411, -0.0728499], [-0.1245505, 1.1328999, -0.0083494], [-0.0181508, -0.1005789, 1.1187297]];
    shown_light(std::array::from_fn(|i| (0..3).map(|j| to709[i][j] * linear[j]).sum::<f64>()))
}

/// (stage 18) What HDR light in BT.709's primaries (relative: 1.0 SDR white) is shown as on an SDR target: tone
/// mapped under SDR white (BT.2390's EETF from 1000 cd/m²) and sRGB-encoded.
pub(crate) fn shown_light(light: [f64; 3]) -> [u8; 3] {
    let white = SDR.sdr_white_nits as f64;
    let mut c = light.map(|v| v.max(0.0));
    let m = c.iter().cloned().fold(0.0, f64::max) * white;
    if m > 0.0 {
        let k = eetf(m, 1000.0, white) / m;
        c = c.map(|v| v * k);
    }
    c.map(|v| byte(srgb_encode(v)))
}

/// The reference's R'G'B' at `x`, `y` of its `w` × `h` (0..1).
fn reference(s: &Stream, w: i32, h: i32, x: i32, y: i32) -> [f64; 3] {
    let sample = |plane: i32| {
        let i = ((plane * h + y) * w + x) as usize * 2;
        u16::from_le_bytes([s.reference[i], s.reference[i + 1]]) as f64 / 65535.0
    };
    // (planes G, B, R)
    [sample(2), sample(0), sample(1)]
}

/// Draws `codec`'s streams and compares each with its reference.
fn streams_match_ffmpeg(g: &mut Gpu, codec: Codec) {
    for s in STREAMS.iter().filter(|s| s.codec == codec) {
        // (What a container says of VP8, VP9 and Theora's colours that their bitstreams don't: BT.709's primaries
        // and transfer, as the streams were tagged. AV1's sequence header says them.)
        let hints = match codec {
            Codec::Av1 => StreamHints::default(),
            _ => StreamHints { h273: Some((1, 1, 2)), ..StreamHints::default() },
        };
        let frame = match first_frame(s, &hints) {
            Ok(f) => f,
            Err(e) => {
                check!(false, "  {}: {e}", s.name);
                continue;
            }
        };
        check!(frame.format == s.format, "  {}: {:?}, want {:?}", s.name, frame.format, s.format);
        let (w, h) = frame.display_size;
        let size = (w * h * 6) as usize;
        check!(s.reference.len() == size, "  {}: {w} x {h}, a reference of {} bytes", s.name, s.reference.len());
        if s.reference.len() != size {
            continue;
        }
        // (the CPU's model of the renderer's conversion, cpu::to_rgba: what the GPU's is to match closely)
        let model = cpu::to_rgba(&frame, cpu::SdrTarget { sdr_white_nits: SDR.sdr_white_nits });
        let Some((_, _, model)) = model else {
            check!(false, "  {}: the CPU's model made nothing of it", s.name);
            continue;
        };
        let got = draw(g, frame, w, h, SDR);
        let pixels = || (0..h).flat_map(move |y| (0..w).map(move |x| (x, y)));
        let ffmpeg = compare(&got, pixels(), |x, y| shown(reference(s, w, h, x, y), s.light));
        let modelled = compare(&got, pixels(), |x, y| {
            let i = ((y * w + x) * 4) as usize;
            [model[i], model[i + 1], model[i + 2]]
        });
        println!(
            "  {}: {:?} {w} x {h}: FFmpeg's off by {} at most, {:.3} on average; the model's by {}, {:.3}",
            s.name, s.format, ffmpeg.worst, ffmpeg.mean, modelled.worst, modelled.mean
        );
        // How close: 8-bit chroma interpolated between texels comes out of the GPU's filtering at 8 bits (the
        // matrix then spreads its half a code over a few: lavapipe's, and most GPUs'); deeper planes' filtering, and
        // planes not subsampled, are exact. FFmpeg's references round once more (16-bit R'G'B'), and HDR's codes are
        // spread by PQ's and HLG's steep curves.
        let filtered8 = s.format.sample_bytes() == 1 && s.format.chroma_shift() != (0, 0);
        let (model_worst, model_mean) = if filtered8 { (3, 0.5) } else { (1, 0.05) };
        let ffmpeg_worst = match s.light {
            Light::Sdr if filtered8 => 4,
            // (16-bit planes as half floats where the device has no 16-bit normalized textures — WebGPU's core:
            // 12-bit codes a code apart there)
            Light::Sdr => 2,
            _ => 6,
        };
        check!(
            ffmpeg.worst <= ffmpeg_worst && ffmpeg.mean <= 0.75,
            "  {}: FFmpeg's off by {} at {:?} ({:?}, want {:?}), {:.3} on average",
            s.name,
            ffmpeg.worst,
            ffmpeg.at,
            got.at(ffmpeg.at.0, ffmpeg.at.1),
            shown(reference(s, w, h, ffmpeg.at.0, ffmpeg.at.1), s.light),
            ffmpeg.mean
        );
        check!(
            modelled.worst <= model_worst && modelled.mean <= model_mean,
            "  {}: the model's off by {} at {:?}, {:.3} on average",
            s.name,
            modelled.worst,
            modelled.at,
            modelled.mean
        );
    }
}

/// How far a picture is from what it should be.
pub(crate) struct Difference {
    pub worst: i32,
    pub at: (i32, i32),
    pub mean: f64,
}

pub(crate) fn compare(
    got: &crate::harness::Pixels,
    pixels: impl Iterator<Item = (i32, i32)>,
    want: impl Fn(i32, i32) -> [u8; 3],
) -> Difference {
    let (mut worst, mut at, mut total, mut n) = (0, (0, 0), 0i64, 0i64);
    for (x, y) in pixels {
        let (p, w) = (got.at(x, y), want(x, y));
        for c in 0..3 {
            let d = (p[c] as i32 - w[c] as i32).abs();
            total += d as i64;
            n += 1;
            if d > worst {
                (worst, at) = (d, (x, y));
            }
        }
    }
    Difference { worst, at, mean: total as f64 / n.max(1) as f64 }
}

/// kompoz-av1's frames: 4:2:0 (chroma left and top-left), 4:2:2, 4:4:4 at 8, 10, 12 bits, BT.709 and BT.601, limited
/// and full range, RGB (the identity matrix), monochrome, PQ and HLG.
pub fn av1_frames_match_ffmpeg(g: &mut Gpu) {
    // (A debug build for the web: kompoz-av1 makes its task context (large: its scratch buffers) on the stack
    // before boxing it, past wasm's 1 MiB; release builds make it in place. `cargo xtask web-gpu-test --release
    // av1` runs it.)
    if cfg!(all(target_family = "wasm", debug_assertions)) {
        println!("  (kompoz-av1 on the web: release builds only; skipped)");
        return;
    }
    streams_match_ffmpeg(g, Codec::Av1);
}

/// kompoz-vpx's VP9 frames: 4:2:0 (an odd size too), 4:2:2, 4:4:0, 4:4:4 at 8, 10, 12 bits, sRGB's G, B, R planes.
pub fn vp9_frames_match_ffmpeg(g: &mut Gpu) {
    streams_match_ffmpeg(g, Codec::Vp9);
}

/// kompoz-theora's frames: 4:2:0, 4:2:2, 4:4:4, chroma centred, BT.601.
pub fn theora_frames_match_ffmpeg(g: &mut Gpu) {
    streams_match_ffmpeg(g, Codec::Theora);
}
