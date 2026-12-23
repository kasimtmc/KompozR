//! Exports through a platform of the test's own (frames and sound made up, a sink that records what it is given)
//! and a renderer that draws nothing: the timeline, speed, sequences, mixing, cancel and errors.

use super::*;
use crate::pipeline::{FrameRenderer, RendererFactory};
use crate::transformer::{exports, output_mime_types};
use kompoz_media_effect::{Presentation, VideoEffects};
use kompoz_media_engine::export::*;
use kompoz_video::{ColorTransfer, GpuVideoFrame, PlaneLayout, VideoColor, VideoLook, VideoPixelFormat};
use std::cell::RefCell;
use std::rc::Rc;
use std::sync::{Arc, Mutex};

/// A media of the test: `duration_us` of video at 30 fps (`w` × `h`) and/or a 440 Hz tone at `rate`.
#[derive(Clone, Copy)]
struct Fake {
    duration_us: i64,
    video: Option<(i32, i32)>,
    audio: Option<(u32, usize)>,
    /// Its sound as some decoders give it: a seek landing 5 ms after where it was asked, every buffer 256 frames
    /// shorter than the time to the next (the buffers' times right, the gaps' samples missing).
    gappy: bool,
}

fn fakes() -> std::collections::HashMap<&'static str, Fake> {
    [
        ("a.mp4", Fake { duration_us: 2_000_000, video: Some((64, 36)), audio: Some((48_000, 2)), gappy: false }),
        ("b.mp4", Fake { duration_us: 1_000_000, video: Some((32, 32)), audio: None, gappy: false }),
        ("music.m4a", Fake { duration_us: 700_000, video: None, audio: Some((44_100, 1)), gappy: false }),
        ("gappy.m4a", Fake { duration_us: 2_000_000, video: None, audio: Some((48_000, 1)), gappy: true }),
        // (HDR10: its video PQ)
        ("pq.mp4", Fake { duration_us: 1_000_000, video: Some((64, 36)), audio: None, gappy: false }),
    ]
    .into_iter()
    .collect()
}

struct FakeVideo {
    info: VideoTrackInfo,
    next: i64,
    duration: i64,
}

impl VideoDecoder for FakeVideo {
    fn info(&self) -> &VideoTrackInfo {
        &self.info
    }
    fn seek(&mut self, time_us: i64) -> Result<(), String> {
        // (key frames each second)
        self.next = time_us / 1_000_000 * 1_000_000;
        Ok(())
    }
    fn next_frame(&mut self) -> Result<Option<(i64, GpuVideoFrame)>, String> {
        if self.next >= self.duration {
            return Ok(None);
        }
        let t = self.next;
        self.next += 33_333;
        let (w, h) = self.info.display_size;
        let (cw, ch) = (((w + 1) / 2) as usize, ((h + 1) / 2) as usize);
        let y = (w * h) as usize;
        let data = vec![128u8; y + 2 * cw * ch];
        let planes = vec![
            PlaneLayout { offset: 0, stride: w as usize },
            PlaneLayout { offset: y, stride: cw },
            PlaneLayout { offset: y + cw * ch, stride: cw },
        ];
        Ok(Some((t, GpuVideoFrame::from_planes(w, h, VideoPixelFormat::I420, VideoColor::default(), data, planes))))
    }
}

/// The test's tone at frame `n` of a media of `rate`.
fn tone(n: i64, rate: i64) -> f32 {
    (n as f32 * 440.0 * std::f32::consts::TAU / rate as f32).sin() * 0.25
}

struct FakeAudio {
    format: PcmFormat,
    /// The next buffer's first frame of sound, and the frame its time says.
    next: i64,
    label: i64,
    /// Whether the next buffer is the first since a seek.
    fresh: bool,
    jumped: bool,
    duration: i64,
    gappy: bool,
}

impl AudioDecoder for FakeAudio {
    fn format(&self) -> PcmFormat {
        self.format
    }
    fn duration_us(&self) -> Option<i64> {
        Some(self.duration)
    }
    fn seek(&mut self, time_us: i64) -> Result<(), String> {
        let late = if self.gappy { 5_000 } else { 0 };
        self.next = (time_us + late) * self.format.sample_rate as i64 / 1_000_000;
        self.label = self.next;
        self.fresh = true;
        Ok(())
    }
    fn next_samples(&mut self) -> Result<Option<(i64, Vec<f32>)>, String> {
        let rate = self.format.sample_rate as i64;
        if self.gappy && !self.jumped && self.next >= rate {
            // (from 1 s, 300 ms missing)
            self.jumped = true;
            self.next += rate * 3 / 10;
            self.label += rate * 3 / 10;
        }
        let t = self.label * 1_000_000 / rate;
        if t >= self.duration {
            return Ok(None);
        }
        // (a phone's AAC decoder: its first buffer 256 frames short, every time after it 256 frames ahead)
        let frames = if self.gappy && self.fresh { 768 } else { 1024 };
        let first = self.next;
        self.next += frames as i64;
        self.label += 1024;
        self.fresh = false;
        let samples =
            (0..frames).flat_map(|i| std::iter::repeat_n(tone(first + i as i64, rate), self.format.channels)).collect();
        Ok(Some((t, samples)))
    }
}

#[derive(Default)]
struct Recorded {
    settings: Option<SinkSettings>,
    video_times: Vec<i64>,
    audio_frames: usize,
    audio_peak: f32,
    /// The sound's first channel.
    audio: Vec<f32>,
    finished: bool,
    abandoned: bool,
}

struct FakeSink {
    recorded: Arc<Mutex<Recorded>>,
    layout: Option<YuvLayout>,
    channels: usize,
    /// Waits this long per picture (a slow encoder: time to cancel).
    slow: bool,
}

impl MediaSink for FakeSink {
    fn video_layout(&self) -> Option<YuvLayout> {
        self.layout
    }
    fn write_video(&mut self, yuv: &[u8], time_us: i64) -> Result<(), String> {
        assert_eq!(yuv.len(), self.layout.unwrap().len());
        if self.slow {
            std::thread::sleep(std::time::Duration::from_millis(20));
        }
        self.recorded.lock().unwrap().video_times.push(time_us);
        Ok(())
    }
    fn write_audio(&mut self, samples: &[f32], _time_us: i64) -> Result<(), String> {
        let mut r = self.recorded.lock().unwrap();
        r.audio_frames += samples.len() / self.channels;
        r.audio_peak = samples.iter().fold(r.audio_peak, |m, v| m.max(v.abs()));
        r.audio.extend(samples.iter().step_by(self.channels));
        Ok(())
    }
    fn finish(self: Box<Self>) -> Result<SinkResult, String> {
        self.recorded.lock().unwrap().finished = true;
        Ok(SinkResult { file_size: 1234, ..SinkResult::default() })
    }
    fn abandon(self: Box<Self>) {
        self.recorded.lock().unwrap().abandoned = true;
    }
}

struct FakePlatform {
    recorded: Arc<Mutex<Recorded>>,
    slow: bool,
    /// Whether it has an HEVC Main 10 encoder.
    hdr_encoder: bool,
    /// The formats it has no encoder of.
    missing: &'static [&'static str],
}

impl ExportPlatform for FakePlatform {
    fn open_video(&self, uri: &str, _hardware: bool) -> Result<Option<Box<dyn VideoDecoder>>, String> {
        let f = *fakes().get(uri).ok_or_else(|| format!("no {uri}"))?;
        Ok(f.video.map(|(w, h)| {
            Box::new(FakeVideo {
                info: VideoTrackInfo {
                    display_size: (w, h),
                    duration_us: Some(f.duration_us),
                    frame_rate: Some(30.0),
                    color: if uri.starts_with("pq") {
                        VideoColor { transfer: ColorTransfer::Pq, ..VideoColor::default() }
                    } else {
                        VideoColor::default()
                    },
                    mime: "video/avc".into(),
                },
                next: 0,
                duration: f.duration_us,
            }) as Box<dyn VideoDecoder>
        }))
    }
    fn open_audio(&self, uri: &str) -> Result<Option<Box<dyn AudioDecoder>>, String> {
        let f = *fakes().get(uri).ok_or_else(|| format!("no {uri}"))?;
        Ok(f.audio.map(|(rate, channels)| {
            Box::new(FakeAudio {
                format: PcmFormat { sample_rate: rate, channels },
                next: 0,
                duration: f.duration_us,
                gappy: f.gappy,
                label: 0,
                fresh: false,
                jumped: false,
            }) as Box<dyn AudioDecoder>
        }))
    }
    fn can_encode(&self, mime: &str, hdr: bool) -> bool {
        !self.missing.contains(&mime) && (!hdr || (self.hdr_encoder && mime == "video/hevc"))
    }
    fn create_sink(&self, settings: &SinkSettings) -> Result<Box<dyn MediaSink>, String> {
        self.recorded.lock().unwrap().settings = Some(settings.clone());
        Ok(Box::new(FakeSink {
            recorded: self.recorded.clone(),
            layout: settings.video.as_ref().map(|v| YuvLayout::packed(v.width, v.height, v.hdr.is_some())),
            channels: settings.audio.as_ref().map_or(1, |a| a.channels),
            slow: self.slow,
        }))
    }
}

struct NoGpu;

impl FrameRenderer for NoGpu {
    fn imports_hardware_buffers(&self) -> bool {
        false
    }
    fn render(
        &mut self,
        _frame: GpuVideoFrame,
        _effects: &VideoEffects,
        _look: Option<&VideoLook>,
        _t: i64,
        layout: &YuvLayout,
    ) -> Result<Vec<u8>, String> {
        Ok(vec![0; layout.len()])
    }
}

fn no_gpu() -> RendererFactory {
    Arc::new(|_, _, _| Ok(Box::new(NoGpu) as Box<dyn FrameRenderer>))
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

fn export(composition: Composition, slow: bool) -> (Arc<Mutex<Recorded>>, Rc<RefCell<Heard>>) {
    export_on(composition, slow, false, no_gpu())
}

fn export_on(
    composition: Composition,
    slow: bool,
    hdr_encoder: bool,
    renderer: RendererFactory,
) -> (Arc<Mutex<Recorded>>, Rc<RefCell<Heard>>) {
    export_with(composition, slow, hdr_encoder, &[], renderer, |b| b)
}

/// An export on a platform without encoders of `missing`, the builder set up by `setup`.
fn export_with(
    composition: Composition,
    slow: bool,
    hdr_encoder: bool,
    missing: &'static [&'static str],
    renderer: RendererFactory,
    setup: impl FnOnce(TransformerBuilder) -> TransformerBuilder,
) -> (Arc<Mutex<Recorded>>, Rc<RefCell<Heard>>) {
    let recorded = Arc::new(Mutex::new(Recorded::default()));
    let heard = Rc::new(RefCell::new(Heard::default()));
    let t = setup(Transformer::Builder())
        .set_export_platform(Arc::new(FakePlatform { recorded: recorded.clone(), slow, hdr_encoder, missing }))
        .set_frame_renderer(renderer)
        .add_listener(Rc::new(Recording(heard.clone())))
        .build();
    t.start(composition, "/tmp/never-written.mp4");
    t.wait_for_completion();
    assert!(!t.is_running());
    (recorded, heard)
}

fn item(uri: &str) -> EditedMediaItemBuilder {
    EditedMediaItem::Builder(MediaItem::from_uri(uri))
}

#[test]
fn a_clipped_sped_up_item_is_timed_and_sized_by_its_effects() {
    let clip = ClippingConfiguration::Builder().set_start_position_ms(500).set_end_position_ms(1_500).build();
    let edited =
        EditedMediaItem::Builder(MediaItem::Builder().set_uri("a.mp4").set_clipping_configuration(clip).build())
            .set_speed(ConstantSpeedProvider(2.0))
            .set_effects(Effects::new(vec![], vec![Presentation::create_for_height(72).into()]))
            .build();
    let (rec, heard) = export(Composition::of_item(edited), false);
    let heard = heard.borrow();
    let result = heard.completed.as_ref().unwrap_or_else(|| panic!("{:?}", heard.error));
    // 1 s at 2×: 0.5 s; 64 × 36 to 72 high: 128 × 72.
    assert_eq!(result.duration_ms, 500);
    assert_eq!((result.width, result.height), (128, 72));
    let r = rec.lock().unwrap();
    assert!(r.finished && !r.abandoned);
    // Frames from 0.5 s to 1.5 s, at half their spacing: 30 of them, the first within a frame of 0 (the source's
    // first after 0.5 s), all under 0.5 s.
    assert!(r.video_times.first().is_some_and(|t| *t < 33_334), "{:?}", r.video_times.first());
    assert!(r.video_times.iter().all(|t| *t < 500_000));
    assert!((r.video_times.len() as i32 - 30).abs() <= 1, "{}", r.video_times.len());
    assert!(r.video_times.windows(2).all(|w| w[1] > w[0]));
    // 0.5 s of sound at 48 kHz.
    assert!((r.audio_frames as i64 - 24_000).abs() <= 1, "{}", r.audio_frames);
    let s = r.settings.as_ref().unwrap();
    assert_eq!(s.video.as_ref().unwrap().mime, "video/avc");
    assert_eq!(s.audio.as_ref().map(|a| (a.sample_rate, a.channels)), Some((48_000, 2)));
}

#[test]
fn sequences_follow_one_another_and_music_loops_under_them() {
    let video = EditedMediaItemSequence::new(vec![item("a.mp4").build(), item("b.mp4").build()], false);
    let music = EditedMediaItemSequence::Builder(vec![item("music.m4a").build()]).set_is_looping(true).build();
    let (rec, heard) = export(Composition::Builder(vec![video, music]).build(), false);
    let heard = heard.borrow();
    let result = heard.completed.as_ref().unwrap_or_else(|| panic!("{:?}", heard.error));
    assert_eq!(result.duration_ms, 3_000);
    let r = rec.lock().unwrap();
    // b's frames after a's 2 s; its 32 × 32 fitted into a's 64 × 36 output.
    assert!(r.video_times.iter().any(|t| *t >= 2_000_000));
    assert!((r.video_times.len() as i32 - 90).abs() <= 2, "{}", r.video_times.len());
    // 3 s of sound: a's tone, then the music alone (b has none), looping past its 0.7 s.
    assert!((r.audio_frames as i64 - 144_000).abs() <= 1, "{}", r.audio_frames);
    // Two tones of 0.25 mixed: up to 0.5.
    assert!(r.audio_peak > 0.3 && r.audio_peak <= 0.5 + 1e-3, "{}", r.audio_peak);
}

#[test]
fn removed_tracks_are_left_out() {
    let (rec, heard) = export(Composition::of_item(item("a.mp4").set_remove_audio(true).build()), false);
    assert!(heard.borrow().completed.is_some());
    let r = rec.lock().unwrap();
    assert!(r.settings.as_ref().unwrap().audio.is_none() && r.audio_frames == 0);
    let (rec, heard) = export(Composition::of_item(item("a.mp4").set_remove_video(true).build()), false);
    assert!(heard.borrow().completed.as_ref().is_some_and(|r| r.video_frame_count == 0));
    assert!(rec.lock().unwrap().settings.as_ref().unwrap().video.is_none());
}

#[test]
fn errors_and_cancels_are_told_or_not_as_media3_does() {
    let (_, heard) = export(Composition::of_item(item("missing.mp4").build()), false);
    let e = heard.borrow().error.clone().unwrap();
    assert_eq!(e.error_code, ExportException::ERROR_CODE_DECODER_INIT_FAILED);
    // No platform: an error saying so (this host's tests have none set).
    let heard = Rc::new(RefCell::new(Heard::default()));
    let t = Transformer::Builder().set_frame_renderer(no_gpu()).add_listener(Rc::new(Recording(heard.clone()))).build();
    t.start(Composition::of_item(item("a.mp4").build()), "/tmp/x.mp4");
    t.wait_for_completion();
    let e = heard.borrow().error.clone().unwrap();
    assert_eq!(e.error_code, ExportException::ERROR_CODE_ENCODING_FORMAT_UNSUPPORTED);
    assert!(e.message.contains("no media export"), "{e}");
    assert!(!Transformer::is_supported() && Transformer::supported_output_mime_types().is_empty());
    assert!(!Transformer::is_hdr_output_supported());
    // A cancel: the file abandoned, no listener told.
    let recorded = Arc::new(Mutex::new(Recorded::default()));
    let heard = Rc::new(RefCell::new(Heard::default()));
    let t = Transformer::Builder()
        .set_export_platform(Arc::new(FakePlatform {
            recorded: recorded.clone(),
            slow: true,
            hdr_encoder: false,
            missing: &[],
        }))
        .set_frame_renderer(no_gpu())
        .add_listener(Rc::new(Recording(heard.clone())))
        .build();
    t.start(Composition::of_item(item("a.mp4").build()), "/tmp/x.mp4");
    let mut holder = ProgressHolder::default();
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(20);
    while recorded.lock().unwrap().video_times.len() < 3 {
        assert!(std::time::Instant::now() < deadline, "the export wrote no pictures");
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
    assert_eq!(t.get_progress(&mut holder), ProgressState::Available);
    assert!(holder.progress < 100);
    t.cancel();
    assert_eq!(t.get_progress(&mut holder), ProgressState::NotStarted);
    for _ in 0..200 {
        if recorded.lock().unwrap().abandoned {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    let r = recorded.lock().unwrap();
    assert!(r.abandoned && !r.finished);
    assert!(heard.borrow().completed.is_none() && heard.borrow().error.is_none());
}

#[test]
fn hdr_is_kept_where_the_device_encodes_it_and_tone_mapped_where_it_does_not() {
    // (the renderer's HDR transfer, as the export asked for it)
    let asked: Arc<Mutex<Vec<Option<ColorTransfer>>>> = Arc::default();
    let renderer = |asked: &Arc<Mutex<Vec<Option<ColorTransfer>>>>| -> RendererFactory {
        let asked = asked.clone();
        Arc::new(move |_, _, hdr| {
            asked.lock().unwrap().push(hdr);
            Ok(Box::new(NoGpu) as Box<dyn FrameRenderer>)
        })
    };
    // An HEVC Main 10 encoder: PQ stays PQ, in HEVC, nothing falls back.
    let (rec, heard) = export_on(Composition::of_item(item("pq.mp4").build()), false, true, renderer(&asked));
    let heard = heard.borrow();
    let result = heard.completed.as_ref().unwrap_or_else(|| panic!("{:?}", heard.error));
    assert_eq!(result.hdr_transfer, Some(ColorTransfer::Pq));
    assert!(heard.fallbacks.is_empty(), "{:?}", heard.fallbacks);
    let video = rec.lock().unwrap().settings.as_ref().unwrap().video.clone().unwrap();
    assert_eq!((video.mime.as_str(), video.hdr.map(|h| h.0)), ("video/hevc", Some(ColorTransfer::Pq)));
    assert_eq!(asked.lock().unwrap().pop(), Some(Some(ColorTransfer::Pq)));
    // None (Media3's fallback): SDR in the format asked for, drawn tone mapped, the listener told before the end.
    let (rec, heard) = export_on(Composition::of_item(item("pq.mp4").build()), false, false, renderer(&asked));
    let heard = heard.borrow();
    let result = heard.completed.as_ref().unwrap_or_else(|| panic!("{:?}", heard.error));
    assert_eq!(result.hdr_transfer, None);
    assert_eq!(heard.fallbacks.len(), 1);
    assert!(heard.fallbacks[0].contains("tone mapped to SDR"), "{:?}", heard.fallbacks);
    let video = rec.lock().unwrap().settings.as_ref().unwrap().video.clone().unwrap();
    assert_eq!((video.mime.as_str(), video.hdr), ("video/avc", None));
    assert_eq!(asked.lock().unwrap().pop(), Some(None));
    // Tone mapping asked for: SDR, and no fallback to tell of.
    let tone_mapped = Composition::Builder(vec![EditedMediaItemSequence::new(vec![item("pq.mp4").build()], false)])
        .set_hdr_mode(HdrMode::ToneMapHdrToSdrUsingOpenGl)
        .build();
    let (_, heard) = export_on(tone_mapped, false, true, renderer(&asked));
    assert!(heard.borrow().fallbacks.is_empty());
    assert_eq!(heard.borrow().completed.as_ref().map(|r| r.hdr_transfer), Some(None));
}

#[test]
fn sound_follows_on_where_a_decoders_times_are_off_and_jumps_where_its_stream_does() {
    // From 0.5 s: the seek lands 5 ms late (silent before it); a phone's AAC decoder's buffers labelled 5.3 ms
    // ahead of their sound, followed one after another, not by their times (which left 5.3 ms of silence and put
    // the sound that late); from 1 s a stretch of 300 ms missing (left silent, the sound following its times).
    let clip = ClippingConfiguration::Builder().set_start_position_ms(500).set_end_position_ms(1_500).build();
    let edited =
        EditedMediaItem::Builder(MediaItem::Builder().set_uri("gappy.m4a").set_clipping_configuration(clip).build())
            .build();
    let (rec, heard) = export(Composition::of_item(edited), false);
    assert!(heard.borrow().completed.is_some(), "{:?}", heard.borrow().error);
    let r = rec.lock().unwrap();
    assert_eq!(r.audio.len(), 48_000);
    assert!(r.audio[..240].iter().all(|v| *v == 0.0));
    // (0.505 s to past 1 s, the buffer it falls in: every sample where it belongs)
    let gone = (240..48_000).find(|k| r.audio[*k] == 0.0).unwrap();
    assert!((24_000..25_100).contains(&gone), "the sound gone at frame {gone}");
    for (k, &got) in r.audio.iter().enumerate().take(gone).skip(240) {
        let want = tone(24_000 + k as i64, 48_000);
        assert!((got - want).abs() < 1e-4, "frame {k}: {got} where the source has {want}");
    }
    // (then 300 ms silent, give or take the times' 256 frames, the sound following its times)
    let back = (gone..48_000).find(|k| r.audio[*k] != 0.0).unwrap();
    assert!((gone + 14_400..=gone + 14_656).contains(&back), "silent from {gone} to {back}");
    let late = back as i64 - gone as i64 - 14_400;
    for (k, &got) in r.audio.iter().enumerate().skip(back) {
        let want = tone(24_000 + k as i64 - late, 48_000);
        assert!((got - want).abs() < 1e-4, "frame {k}: {got} where the source has {want}");
    }
}

#[test]
fn a_format_the_device_lacks_falls_back_to_the_other_of_its_kind() {
    // HEVC asked for, no HEVC encoder: H.264; no AAC encoder: Opus — each said before the end.
    let (rec, heard) = export_with(
        Composition::of_item(item("a.mp4").build()),
        false,
        false,
        &[VIDEO_H265, AUDIO_AAC],
        no_gpu(),
        |b| b.set_video_mime_type(VIDEO_H265),
    );
    let heard = heard.borrow();
    let result = heard.completed.as_ref().unwrap_or_else(|| panic!("{:?}", heard.error));
    assert_eq!(result.video_mime_type.as_deref(), Some(VIDEO_H264));
    assert_eq!(result.audio_mime_type.as_deref(), Some(AUDIO_OPUS));
    assert_eq!(heard.fallbacks, vec!["no video/hevc encoder: video/avc", "no audio/mp4a-latm encoder: audio/opus"]);
    let r = rec.lock().unwrap();
    let s = r.settings.as_ref().unwrap();
    assert_eq!(s.video.as_ref().map(|v| v.mime.as_str()), Some(VIDEO_H264));
    assert_eq!(s.audio.as_ref().map(|a| a.mime.as_str()), Some(AUDIO_OPUS));
}

#[test]
fn no_encoder_of_a_kind_is_an_unsupported_format_and_a_missing_file_is_not_found() {
    let cases: [&'static [&'static str]; 2] = [&[VIDEO_H264, VIDEO_H265], &[AUDIO_AAC, AUDIO_OPUS]];
    for missing in cases {
        let (rec, heard) =
            export_with(Composition::of_item(item("a.mp4").build()), false, false, missing, no_gpu(), |b| b);
        let heard = heard.borrow();
        let e = heard.error.as_ref().expect("an error");
        assert_eq!(e.error_code, ExportException::ERROR_CODE_ENCODING_FORMAT_UNSUPPORTED, "{e}");
        assert!(e.message.contains("encoder"), "{e}");
        // (nothing written: no sink made)
        assert!(rec.lock().unwrap().settings.is_none());
    }
    let (_, heard) = export(Composition::of_item(item("/nonexistent-kompoz-media/a.mp4").build()), false);
    let e = heard.borrow().error.clone().expect("an error");
    assert_eq!(e.error_code, ExportException::ERROR_CODE_IO_FILE_NOT_FOUND, "{e}");
}

#[test]
fn the_probe_says_what_the_platform_encodes() {
    let platform = |missing: &'static [&'static str]| FakePlatform {
        recorded: Arc::default(),
        slow: false,
        hdr_encoder: false,
        missing,
    };
    let all = platform(&[]);
    assert_eq!(output_mime_types(Some(&all)), vec![VIDEO_H264, VIDEO_H265, AUDIO_AAC, AUDIO_OPUS]);
    assert!(exports(Some(&all)));
    let no_hevc_no_opus = platform(&[VIDEO_H265, AUDIO_OPUS]);
    assert_eq!(output_mime_types(Some(&no_hevc_no_opus)), vec![VIDEO_H264, AUDIO_AAC]);
    assert!(exports(Some(&no_hevc_no_opus)));
    // (sound it can't encode, or no video: no exports)
    assert!(!exports(Some(&platform(&[AUDIO_AAC, AUDIO_OPUS]))));
    assert!(!exports(Some(&platform(&[VIDEO_H264, VIDEO_H265]))));
    assert!(output_mime_types(None).is_empty());
    assert!(!exports(None));
}
