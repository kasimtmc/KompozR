//! (stage 20) The media transformer's exports on Linux's GStreamer, for real: tests/media/clip.mp4 (3 s of 320 × 240
//! H.264 at 30 fps, AAC) trimmed to 0.5–2.5 s and transcoded to H.264 and AAC in MP4 by the transformer over
//! `LinuxExport`, then read back by GStreamer (its codec, duration, frames and sound); a sink writing a turned
//! picture read back turned; a file that isn't media refused with GStreamer's words; (stage 20) the clip streamed as
//! fragmented MP4 piece by piece while it is exported (fragments handed on before its last picture, the file the
//! same bytes, read back), Opus and a turned picture in fragments, a clip 8.5 s into a video decoded from the key
//! frame before it (not from 0), (stage 20) two tracks composited (a picture in picture over a crossfade, read back
//! pixel by pixel), (stage 20) the composition player previewing two tracks (played, paused, the paused frame's
//! pixels, a brightness changed redrawn with no decoder reopened, a seek). The pictures are drawn by the GPU renderer where there is a device, else converted
//! on the CPU here (the export's platform side is what is tested). Skipped where GStreamer, an H.264 decoder or
//! encoder, an AAC encoder or mp4mux is missing, unless `KOMPOZ_GSTREAMER_REQUIRED=1`.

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

#[cfg(target_os = "linux")]
mod linux {
    use kompoz_media::linux::LinuxExport;
    use kompoz_media::linux::player::gstreamer_available;
    use kompoz_media_engine::export::{
        AudioDecoder, AudioEncoding, ExportPlatform, FragmentOutput, MediaSink, SinkOutput, SinkResult, SinkSettings,
        VideoDecoder, VideoEncoding, VideoTrackInfo, YuvLayout, set_export_platform,
    };
    use kompoz_media_engine::mp4;
    use kompoz_media_transformer::pipeline::{FrameRenderer, Picture, RendererFactory, gpu_renderer};
    use kompoz_media_transformer::{
        AUDIO_AAC, AUDIO_OPUS, ClippingConfiguration, Composition, EditedMediaItem, ExportException, ExportResult,
        InAppFragmentedMp4Muxer, Listener, MediaItem, Transformer, VIDEO_H264, VIDEO_H265,
    };
    use kompoz_video::{ColorTransfer, GpuVideoFrame, VideoBuffer, VideoPixelFormat};
    use std::cell::RefCell;
    use std::io::Write;
    use std::path::PathBuf;
    use std::rc::Rc;
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::sync::{Arc, Mutex};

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
        fn render(&mut self, picture: &Picture<'_>, layout: &YuvLayout) -> Result<Vec<u8>, String> {
            // (the top layer, filling the picture; none: black)
            let Some(frame) = picture.layers.last().map(|l| &l.frame) else {
                let mut out = vec![16u8; layout.len()];
                out[layout.stride * layout.slice_height..].fill(128);
                return Ok(out);
            };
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
        fn render_rgba(&mut self, picture: &Picture<'_>) -> Result<Vec<u8>, String> {
            // (the top layer, filling the picture, nearest pixels; none: black)
            let (w, h) = picture.drawn_size();
            let (w, h) = (w as usize, h as usize);
            let Some(frame) = picture.layers.last().map(|l| &l.frame) else {
                return Ok([0, 0, 0, 255].repeat(w * h));
            };
            let (fw, fh, rgba) =
                kompoz_video::cpu::to_rgba(frame, Default::default()).ok_or("the frame couldn't be read")?;
            let mut out = vec![0u8; w * h * 4];
            for y in 0..h {
                for x in 0..w {
                    let s = ((y * fh as usize / h) * fw as usize + x * fw as usize / w) * 4;
                    out[(y * w + x) * 4..(y * w + x) * 4 + 4].copy_from_slice(&rgba[s..s + 4]);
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
            output: SinkOutput::Mp4(out.to_string_lossy().to_string()),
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
        let mut video = export.open_video(&out.to_string_lossy(), false).unwrap().expect("a video track");
        assert_eq!(video.info().display_size, (48, 64));
        // (a quarter clockwise, as the player turns it: the file's matrix as GStreamer reads it)
        video.seek(0).unwrap();
        let (_, first) = video.next_frame().unwrap().expect("a frame");
        assert_eq!((first.quarter_turns, first.mirrored, first.width, first.height), (1, false, 64, 48));
        drop((first, video));
        assert_eq!(frames_of(&export, &out.to_string_lossy()).0, 10);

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

    // ---- (stage 20) Fragmented MP4 written as it is made; a clip's start reached from the key frame before it ----

    /// `LinuxExport` with its pictures written and decoded counted (what the stream and the fast start look at).
    struct Counting {
        written: Arc<AtomicUsize>,
        decoded: Arc<AtomicUsize>,
    }

    struct CountingSink(Box<dyn MediaSink>, Arc<AtomicUsize>);

    impl MediaSink for CountingSink {
        fn video_layout(&self) -> Option<YuvLayout> {
            self.0.video_layout()
        }
        fn write_video(&mut self, yuv: &[u8], time_us: i64) -> Result<(), String> {
            self.0.write_video(yuv, time_us)?;
            self.1.fetch_add(1, Ordering::SeqCst);
            Ok(())
        }
        fn write_audio(&mut self, samples: &[f32], time_us: i64) -> Result<(), String> {
            self.0.write_audio(samples, time_us)
        }
        fn finish(self: Box<Self>) -> Result<SinkResult, String> {
            self.0.finish()
        }
        fn abandon(self: Box<Self>) {
            self.0.abandon()
        }
    }

    struct CountingDecoder(Box<dyn VideoDecoder>, Arc<AtomicUsize>);

    impl VideoDecoder for CountingDecoder {
        fn info(&self) -> &VideoTrackInfo {
            self.0.info()
        }
        fn seek(&mut self, time_us: i64) -> Result<(), String> {
            self.0.seek(time_us)
        }
        fn next_frame(&mut self) -> Result<Option<(i64, GpuVideoFrame)>, String> {
            let frame = self.0.next_frame()?;
            if frame.is_some() {
                self.1.fetch_add(1, Ordering::SeqCst);
            }
            Ok(frame)
        }
    }

    impl ExportPlatform for Counting {
        fn open_video(&self, uri: &str, hardware: bool) -> Result<Option<Box<dyn VideoDecoder>>, String> {
            Ok(LinuxExport
                .open_video(uri, hardware)?
                .map(|d| Box::new(CountingDecoder(d, self.decoded.clone())) as Box<dyn VideoDecoder>))
        }
        fn open_audio(&self, uri: &str) -> Result<Option<Box<dyn AudioDecoder>>, String> {
            LinuxExport.open_audio(uri)
        }
        fn can_encode(&self, mime: &str, hdr: bool) -> bool {
            LinuxExport.can_encode(mime, hdr)
        }
        fn create_sink(&self, settings: &SinkSettings) -> Result<Box<dyn MediaSink>, String> {
            Ok(Box::new(CountingSink(LinuxExport.create_sink(settings)?, self.written.clone())))
        }
    }

    /// The stream of a test: each piece as it came, with the pictures written into the encoder by then.
    #[derive(Clone)]
    struct Pieces {
        got: Arc<Mutex<Vec<(Vec<u8>, usize)>>>,
        written: Arc<AtomicUsize>,
    }

    impl Write for Pieces {
        fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
            self.got.lock().unwrap().push((buf.to_vec(), self.written.load(Ordering::SeqCst)));
            Ok(buf.len())
        }
        fn flush(&mut self) -> std::io::Result<()> {
            Ok(())
        }
    }

    /// A box's children (`moov`'s, `moof`'s, `traf`'s).
    fn children<'a>(data: &'a [u8], path: &[&[u8; 4]]) -> Vec<mp4::Mp4Box<'a>> {
        let mut body = data;
        for kind in path {
            body = mp4::find(body, kind).map(|b| b.body).unwrap_or_default();
        }
        mp4::boxes(body)
    }

    #[test]
    fn a_clip_is_streamed_as_fragmented_mp4_piece_by_piece_while_it_is_exported() {
        if !runnable(&LinuxExport) {
            return;
        }
        let (written, decoded) = (Arc::new(AtomicUsize::new(0)), Arc::new(AtomicUsize::new(0)));
        let platform = Arc::new(Counting { written: written.clone(), decoded });
        let out = out_dir().join("streamed.mp4");
        let _ = std::fs::remove_file(&out);
        let stream = Pieces { got: Arc::default(), written: written.clone() };
        let got = stream.got.clone();
        let heard = Rc::new(RefCell::new(Heard::default()));
        let t = Transformer::Builder()
            .set_export_platform(platform)
            .set_video_mime_type(VIDEO_H264)
            .set_audio_mime_type(AUDIO_AAC)
            .set_muxer_factory(InAppFragmentedMp4Muxer::Factory(500))
            .set_frame_renderer(renderer())
            .add_listener(Rc::new(Recording(heard.clone())))
            .build();
        let item = EditedMediaItem::Builder(MediaItem::from_uri(media("clip.mp4"))).build();
        t.start_to_file_and_stream(Composition::of_item(item), out.to_string_lossy(), stream);
        t.wait_for_completion();
        let heard = heard.borrow();
        let result = heard.completed.as_ref().unwrap_or_else(|| panic!("the export failed: {:?}", heard.error));
        eprintln!("{result:?}");
        let total = written.load(Ordering::SeqCst);
        assert!((total as i64 - 90).abs() <= 2, "{total} pictures");
        let got = got.lock().unwrap();

        // Whole pieces, the first the initialization segment, then fragments: the first ones handed on while the
        // export still had pictures to write.
        assert!(got.len() >= 5, "{} pieces", got.len());
        let kinds = |p: &[u8]| mp4::boxes(p).iter().map(|b| b.kind).collect::<Vec<_>>();
        assert_eq!(kinds(&got[0].0), [*b"ftyp", *b"moov"]);
        for (piece, _) in &got[1..] {
            assert_eq!(kinds(piece), [*b"moof", *b"mdat"]);
        }
        let early = got[1..].iter().filter(|(_, by)| *by < total).count();
        assert!(
            early >= 1,
            "no fragment came before the last picture: {:?}",
            got.iter().map(|g| g.1).collect::<Vec<_>>()
        );

        // The file the same bytes, then its index (`mfra`: each track's fragments, what a reader of the file seeks
        // by); its tracks H.264 and AAC, the movie extended by fragments; each fragment's video starting at a key
        // frame, its sound with it.
        let file = std::fs::read(&out).unwrap();
        let joined: Vec<u8> = got.iter().flat_map(|(p, _)| p.clone()).collect();
        assert!(file.starts_with(&joined), "the file doesn't start with what the stream got");
        let index = mp4::boxes(&file[joined.len()..]);
        assert_eq!(index.iter().map(|b| b.kind).collect::<Vec<_>>(), [*b"mfra"]);
        let tfras = mp4::boxes(index[0].body).into_iter().filter(|b| &b.kind == b"tfra").count();
        assert_eq!(tfras, 2);
        assert_eq!(result.file_size_bytes, file.len() as i64);
        let moov = children(&file, &[b"moov"]);
        assert!(moov.iter().any(|b| &b.kind == b"mvex"));
        assert_eq!(moov.iter().filter(|b| &b.kind == b"trak").count(), 2);
        let fragments: Vec<&[u8]> =
            mp4::boxes(&file).into_iter().filter(|b| &b.kind == b"moof").map(|b| b.body).collect();
        assert_eq!(fragments.len(), got.len() - 1);
        for moof in &fragments {
            assert_eq!(mp4::boxes(moof).iter().filter(|b| &b.kind == b"traf").count(), 2);
        }
        // (every picture shown at or after its decoding time — composition offsets of 0 or more, the video's edit
        // list starting where its first picture is shown —, as every reader takes it: a negative offset leaves each
        // its own shift, GStreamer's out of step with the sound)
        let video_trak = &moov.iter().find(|b| &b.kind == b"trak").unwrap().body;
        let edit_start = mp4::find(video_trak, b"edts")
            .and_then(|e| mp4::find(e.body, b"elst"))
            .map(|elst| u64::from_be_bytes(elst.body[16..24].try_into().unwrap()))
            .unwrap_or(0);
        for (n, moof) in fragments.iter().enumerate() {
            let traf = mp4::boxes(moof).into_iter().find(|b| &b.kind == b"traf").unwrap();
            let trun = mp4::find(traf.body, b"trun").unwrap().body;
            let be = |at: usize| u32::from_be_bytes(trun[at..at + 4].try_into().unwrap());
            let offsets: Vec<i32> = (0..be(4) as usize).map(|i| be(24 + i * 16) as i32).collect();
            assert!(offsets.iter().all(|o| *o >= 0), "fragment {n}: {offsets:?}");
            if n == 0 {
                assert_eq!(offsets[0] as u64, edit_start, "the first picture shown where the edit list starts");
            }
        }

        // Read back by GStreamer (qtdemux): H.264, about 3 s, its 90 pictures, the sound.
        let path = out.to_string_lossy().to_string();
        let video = LinuxExport.open_video(&path, false).unwrap().expect("a video track");
        assert_eq!(video.info().mime, VIDEO_H264);
        assert_eq!(video.info().display_size, (320, 240));
        drop(video);
        let (frames, last) = frames_of(&LinuxExport, &path);
        assert!((frames as i64 - 90).abs() <= 2, "{frames} frames");
        assert!((last - 2_966_667).abs() <= 70_000, "the last frame at {last} µs");
        // (sought back to the start after a few pictures: from the first again, all of them)
        let mut video = LinuxExport.open_video(&path, false).unwrap().expect("a video track");
        for _ in 0..5 {
            video.next_frame().unwrap().expect("a picture");
        }
        video.seek(0).unwrap();
        let mut times = Vec::new();
        while let Some((t, _)) = video.next_frame().unwrap() {
            times.push(t);
        }
        assert_eq!(times.first(), Some(&0));
        assert!((times.len() as i64 - 90).abs() <= 2, "{} frames after seeking back", times.len());
        drop(video);
        let mut audio = LinuxExport.open_audio(&path).unwrap().expect("a sound track");
        audio.seek(0).unwrap();
        let mut samples = 0usize;
        let channels = audio.format().channels;
        while let Some((_, s)) = audio.next_samples().unwrap() {
            samples += s.len() / channels;
        }
        assert!((samples as i64 - 144_000).abs() <= 4096, "{samples} frames of sound");
    }

    #[test]
    fn opus_and_a_turned_picture_are_written_into_fragments_and_read_back() {
        if !runnable(&LinuxExport) || !LinuxExport.can_encode(AUDIO_OPUS, false) {
            return eprintln!("skipped: no Opus encoder");
        }
        // 2 s of 64 × 48 H.264 turned a quarter, Opus stereo at 48 kHz, in fragments of half a second.
        let out = out_dir().join("opus-fragments.mp4");
        let output = FragmentOutput::create(Some(&out.to_string_lossy()), None).unwrap();
        let settings = SinkSettings {
            output: SinkOutput::FragmentedMp4 { output, fragment_duration_us: 500_000 },
            video: Some(VideoEncoding {
                mime: VIDEO_H264.into(),
                width: 64,
                height: 48,
                frame_rate: 30.0,
                bitrate: None,
                hdr: None,
            }),
            audio: Some(AudioEncoding { mime: AUDIO_OPUS.into(), sample_rate: 48_000, channels: 2, bitrate: 96_000 }),
            orientation_degrees: 90,
        };
        let mut sink = LinuxExport.create_sink(&settings).unwrap();
        let layout = sink.video_layout().unwrap();
        for i in 0..60i64 {
            let mut yuv = vec![128u8; layout.len()];
            yuv[..layout.stride * layout.slice_height].fill(16 + i as u8 * 3);
            sink.write_video(&yuv, i * 33_333).unwrap();
            // (a 440 Hz tone, 1600 frames a picture)
            let tone: Vec<f32> = (0..1600)
                .flat_map(|k| {
                    let s = ((i * 1600 + k) as f32 * 440.0 * std::f32::consts::TAU / 48_000.0).sin() * 0.3;
                    [s, s]
                })
                .collect();
            sink.write_audio(&tone, i * 33_333).unwrap();
        }
        let written = sink.finish().unwrap();
        let file = std::fs::read(&out).unwrap();
        assert_eq!(written.file_size, file.len() as i64);
        let moofs = mp4::boxes(&file).iter().filter(|b| &b.kind == b"moof").count();
        assert!(moofs >= 3, "{moofs} fragments");
        let path = out.to_string_lossy().to_string();
        let video = LinuxExport.open_video(&path, false).unwrap().expect("a video track");
        assert_eq!(video.info().display_size, (48, 64));
        drop(video);
        assert!((frames_of(&LinuxExport, &path).0 as i64 - 60).abs() <= 1);
        let mut audio = LinuxExport.open_audio(&path).unwrap().expect("a sound track");
        assert_eq!(audio.format().channels, 2);
        audio.seek(0).unwrap();
        let mut samples = 0usize;
        while let Some((_, s)) = audio.next_samples().unwrap() {
            samples += s.len() / 2;
        }
        assert!((samples as i64 - 96_000).abs() <= 4096, "{samples} frames of sound");
    }

    #[test]
    fn a_clip_far_into_a_video_starts_from_the_key_frame_before_it() {
        if !runnable(&LinuxExport) {
            return;
        }
        // 10 s of 64 × 48 H.264 at 30 fps, a key frame each 2 s (the sink's own: KompozR's MP4 file).
        let input = out_dir().join("ten-seconds.mp4");
        let settings = SinkSettings {
            output: SinkOutput::Mp4(input.to_string_lossy().to_string()),
            video: Some(VideoEncoding {
                mime: VIDEO_H264.into(),
                width: 64,
                height: 48,
                frame_rate: 30.0,
                bitrate: None,
                hdr: None,
            }),
            audio: None,
            orientation_degrees: 0,
        };
        let mut sink = LinuxExport.create_sink(&settings).unwrap();
        let layout = sink.video_layout().unwrap();
        for i in 0..300 {
            let mut yuv = vec![128u8; layout.len()];
            yuv[..layout.stride * layout.slice_height].fill(16 + (i % 200) as u8);
            sink.write_video(&yuv, i as i64 * 33_333).unwrap();
        }
        sink.finish().unwrap();

        // From 8.5 s: decoded from the key frame at 8 s, not from 0 (a few pictures before the start, not 255).
        let (written, decoded) = (Arc::new(AtomicUsize::new(0)), Arc::new(AtomicUsize::new(0)));
        let platform = Arc::new(Counting { written: written.clone(), decoded: decoded.clone() });
        let clip = ClippingConfiguration::Builder().set_start_position_ms(8_500).build();
        let item = EditedMediaItem::Builder(
            MediaItem::Builder().set_uri(input.to_string_lossy()).set_clipping_configuration(clip).build(),
        )
        .build();
        let heard = Rc::new(RefCell::new(Heard::default()));
        let t = Transformer::Builder()
            .set_export_platform(platform)
            .set_muxer_factory(InAppFragmentedMp4Muxer::Factory(500))
            .set_frame_renderer(renderer())
            .add_listener(Rc::new(Recording(heard.clone())))
            .build();
        let stream = Pieces { got: Arc::default(), written: written.clone() };
        let started = std::time::Instant::now();
        t.start_to_stream(Composition::of_item(item), stream);
        t.wait_for_completion();
        let heard = heard.borrow();
        let result = heard.completed.as_ref().unwrap_or_else(|| panic!("the export failed: {:?}", heard.error));
        let decoded = decoded.load(Ordering::SeqCst);
        eprintln!("from 8.5 s in {:?}: {decoded} pictures decoded, {result:?}", started.elapsed());
        assert!((result.duration_ms - 1_500).abs() <= 40, "{}", result.duration_ms);
        assert!((written.load(Ordering::SeqCst) as i64 - 45).abs() <= 2);
        // (the 15 from 8 s to 8.5 s, a few more where the encoder reordered pictures; from 0: 300)
        assert!((45..=75).contains(&decoded), "{decoded} pictures decoded for 45 written");
    }

    /// (stage 20) `seconds` of grey `level` (Y), 64 × 48 H.264 at 30 fps, written by the platform's sink.
    fn grey_video(name: &str, level: u8, seconds: i64) -> String {
        let path = out_dir().join(name).to_string_lossy().to_string();
        let settings = SinkSettings {
            output: SinkOutput::Mp4(path.clone()),
            video: Some(VideoEncoding {
                mime: VIDEO_H264.into(),
                width: 64,
                height: 48,
                frame_rate: 30.0,
                bitrate: None,
                hdr: None,
            }),
            audio: None,
            orientation_degrees: 0,
        };
        let mut sink = LinuxExport.create_sink(&settings).unwrap();
        let layout = sink.video_layout().unwrap();
        for i in 0..seconds * 30 {
            let mut yuv = vec![128u8; layout.len()];
            yuv[..layout.stride * layout.slice_height].fill(level);
            sink.write_video(&yuv, i * 33_333).unwrap();
        }
        sink.finish().unwrap();
        path
    }

    #[test]
    fn two_tracks_are_composited_a_picture_in_picture_over_a_crossfade() {
        use kompoz_graphics::Rect;
        use kompoz_media_transformer::{
            EditedMediaItemSequence, TrackLayout, TrackPlacement, Transition, TransitionKind,
        };
        if !runnable(&LinuxExport) {
            return;
        }
        let (dark, bright) = (grey_video("dark.mp4", 40, 2), grey_video("bright.mp4", 200, 2));
        let item = |uri: &str, end_ms: i64| {
            let clip = ClippingConfiguration::Builder().set_end_position_ms(end_ms).build();
            EditedMediaItem::Builder(MediaItem::Builder().set_uri(uri).set_clipping_configuration(clip).build())
        };
        // Track 0 (on top): bright for 1 s in the top left quarter. Track 1: dark for 2 s, then bright coming in
        // over its last second (3 s).
        let crossfade = Transition::new(TransitionKind::Crossfade, 1_000_000).unwrap();
        let top = EditedMediaItemSequence::new(vec![item(&bright, 1_000).build()], false);
        let bottom = EditedMediaItemSequence::new(
            vec![item(&dark, 2_000).build(), item(&bright, 2_000).set_transition_in(crossfade).build()],
            false,
        );
        let layout = TrackLayout::new(
            (128, 96),
            vec![TrackPlacement::new(Rect::new(0.0, 0.0, 0.5, 0.5)), TrackPlacement::full_screen()],
        );
        let composition = Composition::Builder(vec![top, bottom]).set_video_compositor_settings(layout).build();
        let out = out_dir().join("two-tracks.mp4").to_string_lossy().to_string();
        let _ = std::fs::remove_file(&out);
        let gpu = kompoz_media_transformer::gpu::GpuFrames::new(128, 96, None).is_ok();
        let heard = Rc::new(RefCell::new(Heard::default()));
        let t = Transformer::Builder()
            .set_export_platform(Arc::new(LinuxExport))
            .set_frame_renderer(renderer())
            .add_listener(Rc::new(Recording(heard.clone())))
            .build();
        t.start(composition, out.clone());
        t.wait_for_completion();
        let heard = heard.borrow();
        let result = heard.completed.as_ref().unwrap_or_else(|| panic!("the export failed: {:?}", heard.error));
        assert_eq!((result.width, result.height, result.duration_ms), (128, 96, 3_000));
        assert!((result.video_frame_count - 90).abs() <= 1, "{}", result.video_frame_count);
        let (frames, _) = frames_of(&LinuxExport, &out);
        assert!((frames as i64 - 90).abs() <= 2, "{frames} frames");
        if !gpu {
            eprintln!("no GPU device: the pictures not composited, not looked at");
            return;
        }
        // Read back: the picture in picture over the dark track; then (the top track ended) the crossfade a fifth in,
        // at its middle; the bright one alone (luma near 40 and 200 where they are, H.264's loss allowed).
        let mut video = LinuxExport.open_video(&out, false).unwrap().expect("a video track");
        video.seek(0).unwrap();
        let mut seen = Vec::new();
        while let Some((t, frame)) = video.next_frame().unwrap() {
            if [500_000, 1_200_000, 1_500_000, 2_700_000].iter().any(|at| (t - at).abs() < 16_667) {
                let (w, _, rgba) = kompoz_video::cpu::to_rgba(&frame, Default::default()).expect("its pixels");
                let at = |x: usize, y: usize| rgba[(y * w as usize + x) * 4] as i32;
                seen.push((t, at(24, 20), at(100, 70)));
            }
        }
        assert_eq!(seen.len(), 4, "{seen:?}");
        let (bright, dark) = (|v: i32| v > 180, |v: i32| v < 50);
        assert!(bright(seen[0].1) && dark(seen[0].2), "{seen:?}");
        assert!((50..80).contains(&seen[1].2) && (seen[1].1 - seen[1].2).abs() <= 4, "{seen:?}");
        assert!((80..160).contains(&seen[2].2), "{seen:?}");
        assert!(bright(seen[3].1) && bright(seen[3].2), "{seen:?}");
    }

    /// (stage 20) The decoders opened.
    struct Opening(Arc<AtomicUsize>);

    impl ExportPlatform for Opening {
        fn open_video(&self, uri: &str, hardware: bool) -> Result<Option<Box<dyn VideoDecoder>>, String> {
            self.0.fetch_add(1, Ordering::SeqCst);
            LinuxExport.open_video(uri, hardware)
        }
        fn open_audio(&self, uri: &str) -> Result<Option<Box<dyn AudioDecoder>>, String> {
            LinuxExport.open_audio(uri)
        }
        fn can_encode(&self, mime: &str, hdr: bool) -> bool {
            LinuxExport.can_encode(mime, hdr)
        }
        fn create_sink(&self, settings: &SinkSettings) -> Result<Box<dyn MediaSink>, String> {
            LinuxExport.create_sink(settings)
        }
    }

    #[test]
    fn a_composition_is_previewed_and_an_edit_redrawn_without_reopening_its_decoders() {
        use kompoz_coroutines::Dispatcher;
        use kompoz_graphics::Rect;
        use kompoz_media_engine::software_video::sound::{NullDevice, SoundDevice};
        use kompoz_media_player::VideoPlayerState;
        use kompoz_media_transformer::effect::{Brightness, Effect};
        use kompoz_media_transformer::{
            CompositionPlayer, EditedMediaItemSequence, Effects, TrackLayout, TrackPlacement,
        };
        use std::time::{Duration, Instant};
        if !runnable(&LinuxExport) {
            return;
        }
        let (dark, bright) = (grey_video("preview-dark.mp4", 40, 2), grey_video("preview-bright.mp4", 200, 2));
        // Bright in the top left quarter over dark, the dark one's brightness the edit.
        let edit = |brightness: f32| {
            let item = |uri: &str| EditedMediaItem::Builder(MediaItem::from_uri(uri));
            let effects = Effects::new(vec![], vec![Effect::from(Brightness(brightness))]);
            let layout = TrackLayout::new(
                (128, 96),
                vec![TrackPlacement::new(Rect::new(0.0, 0.0, 0.5, 0.5)), TrackPlacement::full_screen()],
            );
            Composition::Builder(vec![
                EditedMediaItemSequence::new(vec![item(&bright).build()], false),
                EditedMediaItemSequence::new(vec![item(&dark).set_effects(effects).build()], false),
            ])
            .set_video_compositor_settings(layout)
            .build()
        };
        let gpu = kompoz_media_transformer::gpu::GpuFrames::new(128, 96, None).is_ok();
        let opens = Arc::new(AtomicUsize::new(0));
        let dispatcher = Dispatcher::new();
        let player = CompositionPlayer::Builder()
            .set_looper(&dispatcher)
            .set_export_platform(Arc::new(Opening(opens.clone())))
            .set_frame_renderer(renderer())
            .set_sound_output(Arc::new(|format, feed| {
                Ok(Box::new(NullDevice::new(format, feed)) as Box<dyn SoundDevice>)
            }))
            .build();
        let start = Instant::now();
        let until = |what: &str, done: &dyn Fn() -> bool| {
            let end = Instant::now() + Duration::from_secs(20);
            while !done() {
                let now = start.elapsed().as_nanos() as i64;
                while let Some(due) = dispatcher.next_deadline().filter(|&d| d <= now) {
                    dispatcher.run_timers(due);
                }
                dispatcher.run_timers(now);
                dispatcher.run_ready();
                assert!(Instant::now() < end, "never: {what}");
                std::thread::sleep(Duration::from_millis(5));
            }
        };
        let output = || player.playback().video_output().and_then(|o| o.current_video());
        let generation = || output().map_or(0, |(g, _)| g);
        player.set_composition(edit(0.0));
        until("open", &|| player.has_media() && output().is_some());
        assert_eq!(player.get_duration(), 2_000);
        // Played half a second, paused: the paused frame the composited picture, 128 × 96 (under 720 high).
        player.play();
        until("played", &|| player.get_current_position() >= 500);
        player.pause();
        until("paused", &|| !player.is_playing());
        std::thread::sleep(Duration::from_millis(100));
        let (_, frame) = output().unwrap();
        assert_eq!(frame.display_size, (128, 96));
        let luma = |frame: &GpuVideoFrame, x: usize, y: usize| {
            let (w, _, rgba) = kompoz_video::cpu::to_rgba(frame, Default::default()).expect("its pixels");
            rgba[(y * w as usize + x) * 4] as i32
        };
        if gpu {
            assert!(luma(&frame, 24, 20) > 180 && luma(&frame, 100, 70) < 60, "the picture in picture over dark");
        }
        // The dark track made brighter: the paused frame drawn again, no decoder opened.
        let opened = opens.load(Ordering::SeqCst);
        let seen = generation();
        player.set_composition(edit(0.3));
        until("redrawn", &|| generation() > seen);
        assert_eq!(opens.load(Ordering::SeqCst), opened, "no decoder reopened");
        let (_, edited) = output().unwrap();
        if gpu {
            assert!(luma(&edited, 100, 70) > luma(&frame, 100, 70) + 30, "brighter");
            assert!(luma(&edited, 24, 20) > 180, "the top track as it was");
        }
        // A seek to 1.5 s: the frame there, no decoder opened.
        let seen = generation();
        player.seek_to_millis(1_500);
        until("sought", &|| player.get_current_position() == 1_500 && generation() > seen);
        assert_eq!(opens.load(Ordering::SeqCst), opened);
        assert!(player.playback().error().is_none());
        player.release();
        dispatcher.run_ready();
    }
}
