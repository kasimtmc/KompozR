//! (stage 20) The media transformer's exports on Linux's GStreamer, for real: tests/media/clip.mp4 (3 s of 320 × 240
//! H.264 at 30 fps, AAC) trimmed to 0.5–2.5 s and transcoded to H.264 and AAC in MP4 by the transformer over
//! `LinuxExport`, then read back by GStreamer (its codec, duration, frames and sound); a sink writing a turned
//! picture read back turned; a file that isn't media refused with GStreamer's words. The pictures are drawn by the
//! GPU renderer where there is a device, else converted on the CPU here (the export's platform side is what is
//! tested). Skipped where GStreamer, an H.264 decoder or encoder, an AAC encoder or mp4mux is missing, unless
//! `KOMPOZ_GSTREAMER_REQUIRED=1`.

// (stage 20) KompozR's own decoders, as an app that added them links them.
kompoz_media_codec::link_codecs!(
    kompoz_media_codec_av1,
    kompoz_media_codec_vpx,
    kompoz_media_codec_theora,
    kompoz_media_codec_opus,
    kompoz_media_codec_vorbis,
    kompoz_media_codec_flac,
    kompoz_media_codec_mp3,
);

#[cfg(target_os = "linux")]
mod linux {
    use kompoz_media::linux::LinuxExport;
    use kompoz_media::linux::player::gstreamer_available;
    use kompoz_media_engine::export::{ExportPlatform, SinkSettings, VideoEncoding, YuvLayout, set_export_platform};
    use kompoz_media_transformer::pipeline::{FrameRenderer, RendererFactory, gpu_renderer};
    use kompoz_media_transformer::{
        AUDIO_AAC, ClippingConfiguration, Composition, EditedMediaItem, ExportException, ExportResult, Listener,
        MediaItem, Transformer, VIDEO_H264, VIDEO_H265,
    };
    use kompoz_video::{ColorTransfer, GpuVideoFrame, VideoBuffer, VideoLook, VideoPixelFormat};
    use std::cell::RefCell;
    use std::path::PathBuf;
    use std::rc::Rc;
    use std::sync::Arc;

    fn media(name: &str) -> String {
        format!("{}/tests/media/{name}", env!("CARGO_MANIFEST_DIR"))
    }

    fn out_dir() -> PathBuf {
        let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("kompoz-gstreamer-export");
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    /// None where the test can run here; else why not (a failure where GStreamer is required).
    fn missing(export: &LinuxExport) -> Option<String> {
        if !gstreamer_available() {
            return Some("no GStreamer".into());
        }
        if !export.can_encode(VIDEO_H264, false) {
            return Some("no H.264 encoder (x264enc of gst-plugins-ugly, or a hardware one) or no mp4mux".into());
        }
        if !export.can_encode(AUDIO_AAC, false) {
            return Some("no AAC encoder (avenc_aac of gst-libav, fdkaacenc, voaacenc or faac)".into());
        }
        if let Err(e) = export.open_video(&media("clip.mp4"), false) {
            return Some(format!("tests/media/clip.mp4 can't be decoded: {e}"));
        }
        None
    }

    /// Whether to go on: false (the test skipped) where it can't run and isn't required to.
    fn runnable(export: &LinuxExport) -> bool {
        match missing(export) {
            None => true,
            Some(why) if std::env::var("KOMPOZ_GSTREAMER_REQUIRED").is_ok_and(|v| v == "1") => {
                panic!("GStreamer is required here: {why}")
            }
            Some(why) => {
                eprintln!("skipped: {why}");
                false
            }
        }
    }

    /// The pictures made NV12 on the CPU (8-bit 4:2:0 in memory, scaled to the nearest pixel), where there is no
    /// GPU device.
    struct CpuFrames;

    impl FrameRenderer for CpuFrames {
        fn imports_hardware_buffers(&self) -> bool {
            false
        }
        fn render(
            &mut self,
            frame: GpuVideoFrame,
            _effects: &kompoz_media_transformer::effect::VideoEffects,
            _look: Option<&VideoLook>,
            _t: i64,
            layout: &YuvLayout,
        ) -> Result<Vec<u8>, String> {
            let VideoBuffer::Planes { data, planes } = &frame.buffer else { return Err("not in memory".into()) };
            let bytes: &[u8] = (**data).as_ref();
            let (fw, fh) = (frame.width as usize, frame.height as usize);
            let (w, h) = (layout.width as usize, layout.height as usize);
            let mut out = vec![0u8; layout.len()];
            let chroma = layout.stride * layout.slice_height;
            for y in 0..h {
                let sy = y * fh / h;
                for x in 0..w {
                    let sx = x * fw / w;
                    out[y * layout.stride + x] = bytes[planes[0].offset + sy * planes[0].stride + sx];
                    if y % 2 == 0 && x % 2 == 0 {
                        let (cx, cy) = (sx / 2, sy / 2);
                        let (cb, cr) = match frame.format {
                            VideoPixelFormat::Nv12 => {
                                let at = planes[1].offset + cy * planes[1].stride + cx * 2;
                                (bytes[at], bytes[at + 1])
                            }
                            VideoPixelFormat::I420 => (
                                bytes[planes[1].offset + cy * planes[1].stride + cx],
                                bytes[planes[2].offset + cy * planes[2].stride + cx],
                            ),
                            other => return Err(format!("{other:?} isn't converted here")),
                        };
                        let at = chroma + (y / 2) * layout.stride + x;
                        out[at] = cb;
                        out[at + 1] = cr;
                    }
                }
            }
            Ok(out)
        }
    }

    /// The GPU's renderer where there is a device, else the CPU's.
    fn renderer() -> RendererFactory {
        match kompoz_media_transformer::gpu::GpuFrames::new(320, 240, None) {
            Ok(_) => gpu_renderer(),
            Err(e) => {
                eprintln!("no GPU device ({e}): the pictures converted on the CPU");
                Arc::new(|_, _, _| Ok(Box::new(CpuFrames) as Box<dyn FrameRenderer>))
            }
        }
    }

    #[derive(Default)]
    struct Heard {
        completed: Option<ExportResult>,
        error: Option<ExportException>,
        fallbacks: Vec<String>,
    }

    struct Recording(Rc<RefCell<Heard>>);

    impl Listener for Recording {
        fn on_completed(&self, _: &Composition, r: &ExportResult) {
            self.0.borrow_mut().completed = Some(r.clone());
        }
        fn on_error(&self, _: &Composition, _: &ExportResult, e: &ExportException) {
            self.0.borrow_mut().error = Some(e.clone());
        }
        fn on_fallback_applied(&self, _: &Composition, reason: &str) {
            self.0.borrow_mut().fallbacks.push(reason.to_string());
        }
    }

    /// A file's frames counted, and its last one's time.
    fn frames_of(export: &LinuxExport, path: &str) -> (usize, i64) {
        let mut video = export.open_video(path, false).unwrap().expect("a video track");
        video.seek(0).unwrap();
        let (mut count, mut last) = (0, 0);
        while let Some((t, _)) = video.next_frame().unwrap() {
            count += 1;
            last = t;
        }
        (count, last)
    }

    #[test]
    fn a_clip_is_trimmed_and_transcoded_to_h264_and_aac_in_mp4() {
        let export = Arc::new(LinuxExport);
        if !runnable(&export) {
            return;
        }
        // The probe an app asks (the platform's export installed as the platform does).
        set_export_platform(Some(export.clone()));
        assert!(Transformer::is_supported());
        let formats = Transformer::supported_output_mime_types();
        assert!(formats.iter().any(|m| m == VIDEO_H264) && formats.iter().any(|m| m == AUDIO_AAC), "{formats:?}");

        let out = out_dir().join("trimmed.mp4");
        let _ = std::fs::remove_file(&out);
        let clip = ClippingConfiguration::Builder().set_start_position_ms(500).set_end_position_ms(2_500).build();
        let item = EditedMediaItem::Builder(
            MediaItem::Builder().set_uri(media("clip.mp4")).set_clipping_configuration(clip).build(),
        )
        .build();
        let heard = Rc::new(RefCell::new(Heard::default()));
        let t = Transformer::Builder()
            .set_video_mime_type(VIDEO_H264)
            .set_audio_mime_type(AUDIO_AAC)
            .set_frame_renderer(renderer())
            .add_listener(Rc::new(Recording(heard.clone())))
            .build();
        let started = std::time::Instant::now();
        t.start_item(item, out.to_string_lossy());
        t.wait_for_completion();
        let heard = heard.borrow();
        let result = heard.completed.as_ref().unwrap_or_else(|| panic!("the export failed: {:?}", heard.error));
        eprintln!("exported in {:?}: {result:?}", started.elapsed());
        assert!(heard.fallbacks.is_empty(), "{:?}", heard.fallbacks);
        assert_eq!(result.video_mime_type.as_deref(), Some(VIDEO_H264));
        assert_eq!(result.audio_mime_type.as_deref(), Some(AUDIO_AAC));
        assert_eq!((result.width, result.height), (320, 240));
        assert_eq!(result.duration_ms, 2_000);
        assert!((result.video_frame_count - 60).abs() <= 2, "{}", result.video_frame_count);
        assert!(result.video_encoder_name.is_some() && result.audio_encoder_name.is_some());
        let size = std::fs::metadata(&out).unwrap().len() as i64;
        assert!(size > 1000 && size == result.file_size_bytes, "{size} {}", result.file_size_bytes);

        // Read back by GStreamer: H.264, 2 s, 60 frames (± 2), sound at the clip's rate.
        let path = out.to_string_lossy().to_string();
        let video = export.open_video(&path, false).unwrap().expect("a video track");
        let info = video.info().clone();
        drop(video);
        assert_eq!(info.mime, VIDEO_H264);
        assert_eq!(info.display_size, (320, 240));
        let duration = info.duration_us.expect("its duration");
        assert!((duration - 2_000_000).abs() <= 100_000, "{duration} µs");
        let (frames, last) = frames_of(&export, &path);
        assert!((frames as i64 - 60).abs() <= 2, "{frames} frames");
        assert!((last - 1_966_667).abs() <= 70_000, "the last frame at {last} µs");
        let mut audio = export.open_audio(&path).unwrap().expect("a sound track");
        let format = audio.format();
        assert_eq!((format.sample_rate, format.channels), (48_000, 2));
        let audio_duration = audio.duration_us().expect("its duration");
        assert!((audio_duration - 2_000_000).abs() <= 100_000, "{audio_duration} µs");
        audio.seek(0).unwrap();
        let mut samples = 0usize;
        while let Some((_, s)) = audio.next_samples().unwrap() {
            samples += s.len() / format.channels;
        }
        // (AAC's priming and padding: a frame or two of 1024 either way)
        assert!((samples as i64 - 96_000).abs() <= 4096, "{samples} frames of sound");
        set_export_platform(None);
    }

    #[test]
    fn a_turned_picture_is_written_turned_and_what_isnt_media_is_refused() {
        let export = LinuxExport;
        if !runnable(&export) {
            return;
        }
        // 10 pictures of 64 × 48, written turned a quarter clockwise: read back as 48 × 64.
        let out = out_dir().join("turned.mp4");
        let settings = SinkSettings {
            path: out.to_string_lossy().to_string(),
            video: Some(VideoEncoding {
                mime: VIDEO_H264.into(),
                width: 64,
                height: 48,
                frame_rate: 30.0,
                bitrate: None,
                hdr: None,
            }),
            audio: None,
            orientation_degrees: 90,
        };
        let mut sink = export.create_sink(&settings).unwrap();
        let layout = sink.video_layout().unwrap();
        assert_eq!((layout.stride, layout.slice_height), (64, 48));
        for i in 0..10 {
            let mut yuv = vec![128u8; layout.len()];
            yuv[..layout.stride * layout.slice_height].fill(16 + i * 20);
            sink.write_video(&yuv, i as i64 * 33_333).unwrap();
        }
        let written = sink.finish().unwrap();
        assert_eq!(written.video_frames, 10);
        assert!(written.file_size > 0);
        let mut video = export.open_video(&settings.path, false).unwrap().expect("a video track");
        assert_eq!(video.info().display_size, (48, 64));
        // (a quarter clockwise, as the player turns it: the file's matrix as GStreamer reads it)
        video.seek(0).unwrap();
        let (_, first) = video.next_frame().unwrap().expect("a frame");
        assert_eq!((first.quarter_turns, first.mirrored, first.width, first.height), (1, false, 64, 48));
        drop((first, video));
        assert_eq!(frames_of(&export, &settings.path).0, 10);

        // Not media: refused, GStreamer's words said.
        let e = export.open_video(concat!(env!("CARGO_MANIFEST_DIR"), "/Cargo.toml"), false).err();
        let e = e.expect("an error");
        assert!(!e.is_empty(), "{e}");
        // A file that isn't there.
        let e = export.open_audio("/nonexistent-kompoz-media/a.mp4").err().expect("an error");
        assert!(e.contains("no such file"), "{e}");
    }

    /// HDR10 (tests/media/hdr10.mp4: 1 s of 128 × 96 HEVC Main 10, PQ) kept: HEVC Main 10 in PQ, read back so.
    /// Where there is a GPU device, an HEVC Main 10 encoder and decoder (skipped otherwise, required or not: the HDR
    /// pictures are the GPU renderer's).
    #[test]
    fn hdr10_is_kept_where_the_system_encodes_hevc_main_10() {
        let export = Arc::new(LinuxExport);
        if !gstreamer_available() || !export.can_encode(VIDEO_H265, true) {
            return eprintln!("skipped: no HEVC Main 10 encoder");
        }
        if kompoz_media_transformer::gpu::GpuFrames::new(128, 96, Some(ColorTransfer::Pq)).is_err() {
            return eprintln!("skipped: no GPU device");
        }
        let input = media("hdr10.mp4");
        if export.open_video(&input, false).is_err() {
            return eprintln!("skipped: no HEVC Main 10 decoder");
        }
        let out = out_dir().join("hdr10.mp4");
        let heard = Rc::new(RefCell::new(Heard::default()));
        let t = Transformer::Builder()
            .set_export_platform(export.clone())
            .add_listener(Rc::new(Recording(heard.clone())))
            .build();
        t.start_item(EditedMediaItem::Builder(MediaItem::from_uri(input)).build(), out.to_string_lossy());
        t.wait_for_completion();
        let heard = heard.borrow();
        let result = heard.completed.as_ref().unwrap_or_else(|| panic!("the export failed: {:?}", heard.error));
        eprintln!("{result:?}");
        assert_eq!(result.hdr_transfer, Some(ColorTransfer::Pq));
        assert_eq!(result.video_mime_type.as_deref(), Some(VIDEO_H265));
        assert!((result.video_frame_count - 10).abs() <= 1, "{}", result.video_frame_count);
        let path = out.to_string_lossy().to_string();
        let video = export.open_video(&path, false).unwrap().expect("a video track");
        assert_eq!(video.info().mime, VIDEO_H265);
        assert_eq!(video.info().color.transfer, ColorTransfer::Pq);
        assert_eq!(video.info().display_size, (128, 96));
    }
}
