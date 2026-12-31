//! (stage 20) The media transformer's exports on the desktop platforms' own decoders and encoders, for real: Media
//! Foundation on Windows (a source reader, Windows' encoders, a sink writer), AVFoundation on macOS (an
//! AVAssetReader, VideoToolbox and AudioToolbox, an AVAssetWriter). The bundled clip (tests/media/clip.mp4: 3 s of
//! 320 × 240 H.264 at 30 fps, AAC at 48 kHz) trimmed to 0.5–2.5 s and exported to H.264 and AAC in MP4, then to HEVC
//! where the platform encodes it (H.264 where it doesn't: the transformer's fallback); each output checked by its
//! boxes — its length, its picture count, its codecs, its sound — and decoded again by the platform.
//! (Stage 20) The same clip exported as fragmented MP4 to a file and a stream at once, piece by piece.
//!
//! The pictures go through the GPU's renderer where a device can be made, else a plain conversion on the CPU (the
//! platform's side is what is tested). Skipped, saying why, where the platform has no H.264 or AAC encoder (a Windows
//! without Media Foundation) unless `KOMPOZ_EXPORT_REQUIRED` is set; other platforms skip it. The transformer's probe
//! (`Transformer::is_supported` and its kin) is checked against the same encoders.

// (stage 20) KompozR's own decoders, as an app that added them links them.
kompoz_media_codec::link_codecs!(
    kompoz_media_codec_av1,
    kompoz_media_codec_vpx,
    kompoz_media_codec_theora,
    kompoz_media_codec_opus,
    kompoz_media_codec_vorbis,
    kompoz_media_codec_flac,
    kompoz_media_codec_mp3,
    kompoz_media_codec_alac,
    kompoz_media_codec_wavpack,
    kompoz_media_codec_ape,
    kompoz_media_codec_dsd,
);

use kompoz_media_engine::export::{ExportPlatform, YuvLayout};
use kompoz_media_transformer::pipeline::{FrameRenderer, Picture, RendererFactory};
use kompoz_media_transformer::{
    AUDIO_AAC, AUDIO_OPUS, ClippingConfiguration, Composition, EditedMediaItem, ExportException, ExportResult,
    InAppFragmentedMp4Muxer, Listener, MediaItem, Transformer, VIDEO_H264, VIDEO_H265,
};
use std::cell::RefCell;
use std::rc::Rc;
use std::sync::Arc;

/// The platform's exports and what it has to encode with, none where it has none of its own.
fn platform() -> Option<(Arc<dyn ExportPlatform>, String)> {
    #[cfg(windows)]
    {
        use kompoz_media::windows::export::{WindowsExport, audio_encoders, video_encoders};
        let names = |list: Vec<kompoz_media::windows::export::EncoderInfo>| {
            list.iter()
                .map(|e| format!("{}{}", e.name, if e.hardware { " (hardware)" } else { "" }))
                .collect::<Vec<_>>()
        };
        let encoders = format!(
            "H.264: {:?}; HEVC: {:?}; HEVC Main 10: {:?}; AAC: {:?}",
            names(video_encoders("video/avc", false)),
            names(video_encoders("video/hevc", false)),
            names(video_encoders("video/hevc", true)),
            names(audio_encoders()),
        );
        Some((Arc::new(WindowsExport), encoders))
    }
    #[cfg(target_os = "macos")]
    {
        use kompoz_media::macos::export::{MacExport, aac_encoder, video_encoders};
        let names = |mime: &str| video_encoders(mime).into_iter().map(|e| e.name).collect::<Vec<_>>();
        let platform: Arc<dyn ExportPlatform> = Arc::new(MacExport);
        let encoders = format!(
            "H.264: {:?}; HEVC: {:?}; HEVC Main 10: {}; AAC: {}",
            names("video/avc"),
            names("video/hevc"),
            platform.can_encode("video/hevc", true),
            aac_encoder(),
        );
        Some((platform, encoders))
    }
    #[cfg(not(any(windows, target_os = "macos")))]
    None
}

/// A plain conversion of a picture's one layer into the encoder's picture on the CPU (no effects nor compositing:
/// the test asks for none).
struct CpuRenderer;

impl FrameRenderer for CpuRenderer {
    fn imports_hardware_buffers(&self) -> bool {
        false
    }

    fn render(&mut self, picture: &Picture<'_>, layout: &YuvLayout) -> Result<Vec<u8>, String> {
        let fitted = rgba_of(picture, (layout.width, layout.height))?;
        Ok(kompoz_media_transformer::yuv::rgba8_to_nv12(&fitted, layout))
    }

    fn render_rgba(&mut self, picture: &Picture<'_>) -> Result<Vec<u8>, String> {
        rgba_of(picture, picture.drawn_size())
    }
}

/// The picture's top layer as RGBA of `size` (nearest pixels, where the frame isn't that size; none: black).
fn rgba_of(picture: &Picture<'_>, (w, h): (i32, i32)) -> Result<Vec<u8>, String> {
    let Some(layer) = picture.layers.last() else {
        return Ok([0, 0, 0, 255].repeat((w * h) as usize));
    };
    let (fw, fh, rgba) =
        kompoz_video::cpu::to_rgba(&layer.frame, Default::default()).ok_or("the frame couldn't be read")?;
    let (w, h) = (w as usize, h as usize);
    let mut fitted = vec![0u8; w * h * 4];
    for y in 0..h {
        for x in 0..w {
            let (sx, sy) = (x * fw as usize / w, y * fh as usize / h);
            let s = (sy * fw as usize + sx) * 4;
            fitted[(y * w + x) * 4..(y * w + x) * 4 + 4].copy_from_slice(&rgba[s..s + 4]);
        }
    }
    Ok(fitted)
}

/// The GPU's renderer, else the CPU's.
fn renderer() -> RendererFactory {
    Arc::new(|w, h, hdr| match kompoz_media_transformer::gpu::GpuFrames::new(w, h, hdr) {
        Ok(gpu) => {
            eprintln!("renderer: the GPU's");
            Ok(Box::new(gpu) as Box<dyn FrameRenderer>)
        }
        Err(e) => {
            eprintln!("renderer: the CPU's (no GPU device: {e})");
            Ok(Box::new(CpuRenderer) as Box<dyn FrameRenderer>)
        }
    })
}

#[derive(Default)]
struct Heard {
    completed: Option<ExportResult>,
    error: Option<ExportException>,
    fallbacks: Vec<String>,
}

struct Recording(Rc<RefCell<Heard>>);

impl Listener for Recording {
    fn on_completed(&self, _c: &Composition, r: &ExportResult) {
        self.0.borrow_mut().completed = Some(r.clone());
    }
    fn on_error(&self, _c: &Composition, _r: &ExportResult, e: &ExportException) {
        self.0.borrow_mut().error = Some(e.clone());
    }
    fn on_fallback_applied(&self, _c: &Composition, reason: &str) {
        self.0.borrow_mut().fallbacks.push(reason.to_string());
    }
}

// ---- The output's boxes ----

/// The boxes of `data` (an MP4 file's level, or a box's payload): their types and payloads.
fn boxes(data: &[u8]) -> Vec<([u8; 4], &[u8])> {
    let mut out = Vec::new();
    let mut at = 0usize;
    while at + 8 <= data.len() {
        let size = u32::from_be_bytes(data[at..at + 4].try_into().unwrap()) as usize;
        let kind: [u8; 4] = data[at + 4..at + 8].try_into().unwrap();
        let (header, size) = match size {
            1 if at + 16 <= data.len() => (16, u64::from_be_bytes(data[at + 8..at + 16].try_into().unwrap()) as usize),
            0 => (8, data.len() - at),
            s => (8, s),
        };
        if size < header || at + size > data.len() {
            break;
        }
        out.push((kind, &data[at + header..at + size]));
        at += size;
    }
    out
}

fn child<'a>(data: &'a [u8], kind: &[u8; 4]) -> Option<&'a [u8]> {
    boxes(data).into_iter().find(|b| &b.0 == kind).map(|b| b.1)
}

fn be32(b: &[u8], at: usize) -> u64 {
    u32::from_be_bytes(b[at..at + 4].try_into().unwrap()) as u64
}

fn be64(b: &[u8], at: usize) -> u64 {
    u64::from_be_bytes(b[at..at + 8].try_into().unwrap())
}

/// A full box's time scale and duration (mvhd, mdhd), as seconds.
fn seconds(full: &[u8]) -> f64 {
    let (scale, duration) =
        if full[0] == 1 { (be32(full, 20), be64(full, 24)) } else { (be32(full, 12), be32(full, 16)) };
    duration as f64 / scale.max(1) as f64
}

/// One track of the output: its handler (`vide`, `soun`), its first sample entry's codec, its samples, its length.
#[derive(Debug)]
struct Track {
    handler: String,
    codec: String,
    samples: u64,
    seconds: f64,
}

/// The file's length (its movie header's) and its tracks.
fn read_mp4(data: &[u8]) -> (f64, Vec<Track>) {
    let moov = child(data, b"moov").expect("no moov box");
    let length = seconds(child(moov, b"mvhd").expect("no mvhd"));
    let tracks = boxes(moov)
        .into_iter()
        .filter(|b| &b.0 == b"trak")
        .map(|(_, trak)| {
            let mdia = child(trak, b"mdia").expect("no mdia");
            let handler = String::from_utf8_lossy(&child(mdia, b"hdlr").expect("no hdlr")[8..12]).to_string();
            let stbl = child(child(mdia, b"minf").expect("no minf"), b"stbl").expect("no stbl");
            let stsd = child(stbl, b"stsd").expect("no stsd");
            let codec = String::from_utf8_lossy(&stsd[12..16]).to_string();
            let samples = be32(child(stbl, b"stsz").expect("no stsz"), 8);
            Track { handler, codec, samples, seconds: seconds(child(mdia, b"mdhd").expect("no mdhd")) }
        })
        .collect();
    (length, tracks)
}

/// The clip trimmed to 0.5–2.5 s, exported as `video_mime` and AAC into `name`: what the listener heard and the
/// output's path.
fn export(
    platform: &Arc<dyn ExportPlatform>,
    video_mime: &str,
    name: &str,
) -> (Rc<RefCell<Heard>>, std::path::PathBuf) {
    let input = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/media/clip.mp4");
    let dir = std::path::Path::new(env!("CARGO_TARGET_TMPDIR")).join("platform-export");
    std::fs::create_dir_all(&dir).unwrap();
    let output = dir.join(name);
    let _ = std::fs::remove_file(&output);
    let item = EditedMediaItem::Builder(
        MediaItem::Builder()
            .set_uri(input.display().to_string())
            .set_clipping_configuration(
                ClippingConfiguration::Builder().set_start_position_ms(500).set_end_position_ms(2500).build(),
            )
            .build(),
    )
    .build();
    let heard = Rc::new(RefCell::new(Heard::default()));
    let transformer = Transformer::Builder()
        .set_export_platform(platform.clone())
        .set_frame_renderer(renderer())
        .set_video_mime_type(video_mime)
        .set_audio_mime_type(AUDIO_AAC)
        .add_listener(Rc::new(Recording(heard.clone())))
        .build();
    let started = std::time::Instant::now();
    transformer.start_item(item, output.display().to_string());
    transformer.wait_for_completion();
    eprintln!("{name}: exported in {:.1} s", started.elapsed().as_secs_f64());
    (heard, output)
}

/// The export's output checked: what the transformer said, the file's boxes, the platform decoding it again.
fn check(platform: &Arc<dyn ExportPlatform>, heard: &Heard, output: &std::path::Path, codecs: &[&str], mime: &str) {
    if let Some(e) = &heard.error {
        panic!("{}: the export failed: {} ({})", output.display(), e.message, e.get_error_code_name());
    }
    let result = heard.completed.as_ref().expect("the export told no end");
    eprintln!("{}: {result:?}", output.display());
    assert_eq!(result.video_mime_type.as_deref(), Some(mime));
    assert_eq!(result.audio_mime_type.as_deref(), Some(AUDIO_AAC));
    assert_eq!((result.width, result.height), (320, 240));
    assert!((result.duration_ms - 2000).abs() <= 50, "{} ms", result.duration_ms);
    assert!((result.video_frame_count - 60).abs() <= 2, "{} pictures", result.video_frame_count);
    assert!(result.file_size_bytes > 10_000, "{} bytes", result.file_size_bytes);

    // The file's boxes: its length, a video track of the codec with its pictures, an AAC track.
    let data = std::fs::read(output).expect("no output file");
    let (length, tracks) = read_mp4(&data);
    eprintln!("{}: {length:.3} s, {tracks:?}", output.display());
    assert!((length - 2.0).abs() < 0.15, "the file is {length} s long");
    let video = tracks.iter().find(|t| t.handler == "vide").expect("no video track");
    assert!(codecs.contains(&video.codec.as_str()), "the video is {}", video.codec);
    assert!((video.samples as i64 - 60).abs() <= 2, "{} pictures in the file", video.samples);
    assert!((video.seconds - 2.0).abs() < 0.15, "the video is {} s long", video.seconds);
    let sound = tracks.iter().find(|t| t.handler == "soun").expect("no sound track");
    assert_eq!(sound.codec, "mp4a");
    assert!((sound.seconds - 2.0).abs() < 0.15, "the sound is {} s long", sound.seconds);
    // (AAC's frames are 1024 samples: about 94 in 2 s at 48 kHz)
    assert!(sound.samples >= 80, "{} sound frames", sound.samples);

    // Decoded again by the platform: its pictures and its sound.
    let uri = output.display().to_string();
    let mut decoder = platform.open_video(&uri, false).expect("the output can't be opened").expect("no video track");
    assert_eq!(decoder.info().mime, mime);
    let mut pictures = 0;
    let mut last = 0;
    while let Some((at, frame)) = decoder.next_frame().expect("the output's pictures can't be decoded") {
        assert_eq!(frame.display_size, (320, 240));
        pictures += 1;
        last = at;
    }
    assert!((pictures as i64 - 60).abs() <= 2, "{pictures} pictures decoded");
    assert!(last > 1_800_000 && last < 2_100_000, "the last picture at {last} µs");
    let mut sound = platform.open_audio(&uri).expect("the output's sound can't be opened").expect("no sound track");
    let format = sound.format();
    let mut frames = 0usize;
    while let Some((_, samples)) = sound.next_samples().expect("the output's sound can't be decoded") {
        frames += samples.len() / format.channels.max(1);
    }
    let heard_s = frames as f64 / format.sample_rate as f64;
    assert!((heard_s - 2.0).abs() < 0.15, "{heard_s} s of sound decoded ({format:?})");
}

#[test]
fn exports_a_trimmed_clip_to_h264_and_aac_then_hevc() {
    let Some((platform, encoders)) = platform() else {
        eprintln!("skipped: the platform exports with its own encoders on Windows and macOS (this test's)");
        return;
    };
    eprintln!("encoders: {encoders}");
    if !platform.can_encode(VIDEO_H264, false) || !platform.can_encode(AUDIO_AAC, false) {
        assert!(
            std::env::var_os("KOMPOZ_EXPORT_REQUIRED").is_none(),
            "no H.264 or AAC encoder here ({encoders}) and KOMPOZ_EXPORT_REQUIRED is set"
        );
        eprintln!("skipped: no H.264 or AAC encoder here ({encoders})");
        return;
    }

    // H.264 and AAC.
    let (heard, output) = export(&platform, VIDEO_H264, "clip-h264.mp4");
    check(&platform, &heard.borrow(), &output, &["avc1", "avc3"], VIDEO_H264);
    assert!(heard.borrow().fallbacks.is_empty(), "{:?}", heard.borrow().fallbacks);

    // HEVC where the platform encodes it, else H.264 instead (the transformer's fallback, told to the listener).
    let hevc = platform.can_encode(VIDEO_H265, false);
    let (heard, output) = export(&platform, VIDEO_H265, "clip-hevc.mp4");
    if hevc {
        check(&platform, &heard.borrow(), &output, &["hvc1", "hev1"], VIDEO_H265);
        assert!(heard.borrow().fallbacks.is_empty(), "{:?}", heard.borrow().fallbacks);
    } else {
        check(&platform, &heard.borrow(), &output, &["avc1", "avc3"], VIDEO_H264);
        let fallbacks = heard.borrow().fallbacks.clone();
        assert!(fallbacks.iter().any(|f| f.contains("video/hevc")), "no fallback told: {fallbacks:?}");
    }
    eprintln!("exported: H.264 and AAC, then {}", if hevc { "HEVC" } else { "H.264 for HEVC (no HEVC encoder)" });
}

/// The transformer's probe (`Transformer::is_supported`, `supported_output_mime_types`, `is_hdr_output_supported`)
/// over the platform's exports, set as kompoz-media sets them when the platform starts: what it reports is what the
/// platform encodes (H.264 and AAC on every Windows with Media Foundation and every Mac; HEVC and HEVC Main 10 where
/// an encoder takes them; no Opus on either).
#[test]
fn the_probe_reports_what_the_platform_encodes() {
    let Some((platform, encoders)) = platform() else {
        eprintln!("skipped: the platform exports with its own encoders on Windows and macOS (this test's)");
        return;
    };
    kompoz_media_engine::export::set_export_platform(Some(platform.clone()));
    let types = Transformer::supported_output_mime_types();
    let supported = Transformer::is_supported();
    let hdr = Transformer::is_hdr_output_supported();
    eprintln!("probe: supported {supported}, {types:?}, HDR {hdr} (encoders: {encoders})");
    let h264 = platform.can_encode(VIDEO_H264, false);
    let aac = platform.can_encode(AUDIO_AAC, false);
    if !h264 || !aac {
        assert!(
            std::env::var_os("KOMPOZ_EXPORT_REQUIRED").is_none(),
            "no H.264 or AAC encoder here ({encoders}) and KOMPOZ_EXPORT_REQUIRED is set"
        );
    }
    assert_eq!(supported, h264 && aac, "is_supported against the encoders ({encoders})");
    assert_eq!(types.iter().any(|t| t == VIDEO_H264), h264, "{types:?}");
    assert_eq!(types.iter().any(|t| t == VIDEO_H265), platform.can_encode(VIDEO_H265, false), "{types:?}");
    assert_eq!(types.iter().any(|t| t == AUDIO_AAC), aac, "{types:?}");
    assert!(!types.iter().any(|t| t == AUDIO_OPUS), "no Opus encoder here: {types:?}");
    assert_eq!(hdr, platform.can_encode(VIDEO_H265, true), "is_hdr_output_supported");
    #[cfg(target_os = "macos")]
    assert!(supported && types.iter().any(|t| t == VIDEO_H265), "every Mac encodes H.264, HEVC and AAC: {types:?}");
}

/// A stream of the test's: each piece as it came.
#[derive(Clone, Default)]
struct Pieces(Arc<std::sync::Mutex<Vec<Vec<u8>>>>);

impl std::io::Write for Pieces {
    fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
        self.0.lock().unwrap().push(buf.to_vec());
        Ok(buf.len())
    }
    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

/// (stage 20) Fragmented MP4 written as it is made (`InAppFragmentedMp4Muxer`): the clip trimmed to 0.5–2.5 s, in
/// fragments of half a second, to a file and a stream at once — Media Foundation's fragmented MP4 sink on Windows,
/// AVAssetWriter's segments on macOS (11 and later). The stream gets whole pieces, the initialization segment first
/// (`ftyp`, `moov`), then fragments (`moof`, `mdat`); the file is as long, and decoded again by the platform: its
/// pictures and its sound.
#[test]
fn exports_fragmented_mp4_to_a_file_and_a_stream_piece_by_piece() {
    let Some((platform, encoders)) = platform() else {
        eprintln!("skipped: the platform exports with its own encoders on Windows and macOS (this test's)");
        return;
    };
    if !platform.can_encode(VIDEO_H264, false) || !platform.can_encode(AUDIO_AAC, false) {
        assert!(
            std::env::var_os("KOMPOZ_EXPORT_REQUIRED").is_none(),
            "no H.264 or AAC encoder here ({encoders}) and KOMPOZ_EXPORT_REQUIRED is set"
        );
        eprintln!("skipped: no H.264 or AAC encoder here ({encoders})");
        return;
    }
    let input = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/media/clip.mp4");
    let dir = std::path::Path::new(env!("CARGO_TARGET_TMPDIR")).join("platform-export");
    std::fs::create_dir_all(&dir).unwrap();
    let output = dir.join("clip-fragmented.mp4");
    let _ = std::fs::remove_file(&output);
    let item = EditedMediaItem::Builder(
        MediaItem::Builder()
            .set_uri(input.display().to_string())
            .set_clipping_configuration(
                ClippingConfiguration::Builder().set_start_position_ms(500).set_end_position_ms(2500).build(),
            )
            .build(),
    )
    .build();
    let heard = Rc::new(RefCell::new(Heard::default()));
    let stream = Pieces::default();
    let pieces = stream.0.clone();
    let transformer = Transformer::Builder()
        .set_export_platform(platform.clone())
        .set_frame_renderer(renderer())
        .set_video_mime_type(VIDEO_H264)
        .set_audio_mime_type(AUDIO_AAC)
        .set_muxer_factory(InAppFragmentedMp4Muxer::Factory(500))
        .add_listener(Rc::new(Recording(heard.clone())))
        .build();
    transformer.start_to_file_and_stream(Composition::of_item(item), output.display().to_string(), stream);
    transformer.wait_for_completion();
    let heard = heard.borrow();
    if let Some(e) = &heard.error {
        panic!("the fragmented export failed: {} ({})", e.message, e.get_error_code_name());
    }
    let result = heard.completed.as_ref().expect("the export told no end");
    eprintln!("fragmented: {result:?}");
    assert!((result.duration_ms - 2000).abs() <= 50, "{} ms", result.duration_ms);

    // The stream's pieces: whole boxes, the initialization segment, then fragments.
    let pieces = pieces.lock().unwrap();
    let kinds: Vec<Vec<[u8; 4]>> = pieces.iter().map(|p| boxes(p).iter().map(|b| b.0).collect()).collect();
    eprintln!("fragmented: {} pieces: {kinds:?}", pieces.len());
    assert!(kinds[0].contains(b"ftyp") && kinds[0].contains(b"moov"), "{:?}", kinds[0]);
    let fragments = kinds.iter().filter(|k| k.contains(b"moof")).count();
    assert!(fragments >= 3, "{fragments} fragments in 2 s of half a second each");
    assert!(kinds.iter().all(|k| !k.is_empty()), "a piece that isn't whole boxes: {kinds:?}");
    let streamed: usize = pieces.iter().map(Vec::len).sum();
    let file = std::fs::read(&output).expect("no output file");
    assert_eq!(file.len(), streamed, "the file and the stream differ in length");
    assert_eq!(result.file_size_bytes, file.len() as i64);
    let moov = child(&file, b"moov").expect("no moov");
    assert!(child(moov, b"mvex").is_some(), "the movie isn't extended by fragments");

    // Decoded again by the platform.
    let uri = output.display().to_string();
    let mut decoder = platform.open_video(&uri, false).expect("the output can't be opened").expect("no video track");
    let mut pictures = 0;
    while decoder.next_frame().expect("the output's pictures can't be decoded").is_some() {
        pictures += 1;
    }
    assert!((pictures as i64 - 60).abs() <= 2, "{pictures} pictures decoded");
    let mut sound = platform.open_audio(&uri).expect("the output's sound can't be opened").expect("no sound track");
    let format = sound.format();
    let mut frames = 0usize;
    while let Some((_, samples)) = sound.next_samples().expect("the output's sound can't be decoded") {
        frames += samples.len() / format.channels.max(1);
    }
    let heard_s = frames as f64 / format.sample_rate as f64;
    assert!((heard_s - 2.0).abs() < 0.15, "{heard_s} s of sound decoded ({format:?})");
}
