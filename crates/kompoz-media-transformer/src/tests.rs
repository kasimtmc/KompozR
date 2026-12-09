//! Exports through a platform of the test's own (frames and sound made up, a sink that records what it is given)
//! and a renderer that draws nothing: the timeline, speed, sequences, mixing, cancel and errors.

use super::*;
use crate::pipeline::{FrameRenderer, RendererFactory};
use kompoz_graphics::video::{GpuVideoFrame, PlaneLayout, VideoColor, VideoLook, VideoPixelFormat};
use kompoz_media_effect::{Presentation, VideoEffects};
use kompoz_media_engine::export::*;
use std::cell::RefCell;
use std::rc::Rc;
use std::sync::{Arc, Mutex};

/// A media of the test: `duration_us` of video at 30 fps (`w` × `h`) and/or a 440 Hz tone at `rate`.
#[derive(Clone, Copy)]
struct Fake {
    duration_us: i64,
    video: Option<(i32, i32)>,
    audio: Option<(u32, usize)>,
}

fn fakes() -> std::collections::HashMap<&'static str, Fake> {
    [
        ("a.mp4", Fake { duration_us: 2_000_000, video: Some((64, 36)), audio: Some((48_000, 2)) }),
        ("b.mp4", Fake { duration_us: 1_000_000, video: Some((32, 32)), audio: None }),
        ("music.m4a", Fake { duration_us: 700_000, video: None, audio: Some((44_100, 1)) }),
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

struct FakeAudio {
    format: PcmFormat,
    next: i64,
    duration: i64,
}

impl AudioDecoder for FakeAudio {
    fn format(&self) -> PcmFormat {
        self.format
    }
    fn duration_us(&self) -> Option<i64> {
        Some(self.duration)
    }
    fn seek(&mut self, time_us: i64) -> Result<(), String> {
        self.next = time_us;
        Ok(())
    }
    fn next_samples(&mut self) -> Result<Option<(i64, Vec<f32>)>, String> {
        if self.next >= self.duration {
            return Ok(None);
        }
        let t = self.next;
        let frames = 1024usize;
        let rate = self.format.sample_rate as i64;
        self.next += frames as i64 * 1_000_000 / rate;
        let first = t * rate / 1_000_000;
        let samples = (0..frames)
            .flat_map(|i| {
                let v = ((first + i as i64) as f32 * 440.0 * std::f32::consts::TAU / rate as f32).sin() * 0.25;
                std::iter::repeat_n(v, self.format.channels)
            })
            .collect();
        Ok(Some((t, samples)))
    }
}

#[derive(Default)]
struct Recorded {
    settings: Option<SinkSettings>,
    video_times: Vec<i64>,
    audio_frames: usize,
    audio_peak: f32,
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
                    color: VideoColor::default(),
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
            Box::new(FakeAudio { format: PcmFormat { sample_rate: rate, channels }, next: 0, duration: f.duration_us })
                as Box<dyn AudioDecoder>
        }))
    }
    fn can_encode(&self, _mime: &str, hdr: bool) -> bool {
        !hdr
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
}

struct Recording(Rc<RefCell<Heard>>);

impl Listener for Recording {
    fn on_completed(&self, _c: &Composition, r: &ExportResult) {
        self.0.borrow_mut().completed = Some(r.clone());
    }
    fn on_error(&self, _c: &Composition, _r: &ExportResult, e: &ExportException) {
        self.0.borrow_mut().error = Some(e.clone());
    }
}

fn export(composition: Composition, slow: bool) -> (Arc<Mutex<Recorded>>, Rc<RefCell<Heard>>) {
    let recorded = Arc::new(Mutex::new(Recorded::default()));
    let heard = Rc::new(RefCell::new(Heard::default()));
    let t = Transformer::Builder()
        .set_export_platform(Arc::new(FakePlatform { recorded: recorded.clone(), slow }))
        .set_frame_renderer(no_gpu())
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
    assert!(heard.borrow().error.as_ref().unwrap().message.contains("isn't supported on this platform"));
    // A cancel: the file abandoned, no listener told.
    let recorded = Arc::new(Mutex::new(Recorded::default()));
    let heard = Rc::new(RefCell::new(Heard::default()));
    let t = Transformer::Builder()
        .set_export_platform(Arc::new(FakePlatform { recorded: recorded.clone(), slow: true }))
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
