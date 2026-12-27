//! Media3's `Transformer`: starts an export of a composition to an MP4 file on a thread of its own; its progress
//! asked at any time (0..100), cancelled at any time; its end told to its listeners on the UI thread (the thread
//! that started it, through its main dispatcher, as Media3 calls them on the application's looper).

use crate::composition::{Composition, EditedMediaItem};
use crate::muxer::{InAppFragmentedMp4MuxerFactory, MuxerFactory};
use crate::pipeline::{self, Job, RendererFactory};
use kompoz_media_engine::export::{ExportPlatform, export_platform};
use kompoz_video::ColorTransfer;
use std::cell::RefCell;
use std::rc::Rc;
use std::sync::atomic::{AtomicBool, AtomicI32, Ordering};
use std::sync::{Arc, Condvar, Mutex};
use std::task::Waker;

/// Media3's `ExportResult`: what an export wrote.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ExportResult {
    pub duration_ms: i64,
    pub file_size_bytes: i64,
    pub video_frame_count: i64,
    pub width: i32,
    pub height: i32,
    pub video_mime_type: Option<String>,
    pub audio_mime_type: Option<String>,
    pub sample_rate: i32,
    pub channel_count: i32,
    pub video_encoder_name: Option<String>,
    pub audio_encoder_name: Option<String>,
    /// The output's HDR transfer (PQ or HLG), none: SDR.
    pub hdr_transfer: Option<ColorTransfer>,
    pub average_video_bitrate: Option<i32>,
    pub average_audio_bitrate: Option<i32>,
}

/// Media3's `ExportException`: why an export failed, by Media3's error codes.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ExportException {
    pub error_code: i32,
    pub message: String,
}

impl std::fmt::Display for ExportException {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{} ({})", self.message, self.get_error_code_name())
    }
}

impl std::error::Error for ExportException {}

impl ExportException {
    pub const ERROR_CODE_UNSPECIFIED: i32 = 1000;
    pub const ERROR_CODE_FAILED_RUNTIME_CHECK: i32 = 1001;
    pub const ERROR_CODE_IO_UNSPECIFIED: i32 = 2000;
    pub const ERROR_CODE_IO_FILE_NOT_FOUND: i32 = 2005;
    pub const ERROR_CODE_DECODER_INIT_FAILED: i32 = 3001;
    pub const ERROR_CODE_DECODING_FAILED: i32 = 3002;
    pub const ERROR_CODE_DECODING_FORMAT_UNSUPPORTED: i32 = 3003;
    pub const ERROR_CODE_ENCODER_INIT_FAILED: i32 = 4001;
    pub const ERROR_CODE_ENCODING_FAILED: i32 = 4002;
    pub const ERROR_CODE_ENCODING_FORMAT_UNSUPPORTED: i32 = 4003;
    pub const ERROR_CODE_VIDEO_FRAME_PROCESSING_FAILED: i32 = 5001;
    pub const ERROR_CODE_AUDIO_PROCESSING_FAILED: i32 = 6001;
    pub const ERROR_CODE_MUXING_FAILED: i32 = 7001;

    pub fn new(error_code: i32, message: impl Into<String>) -> ExportException {
        ExportException { error_code, message: message.into() }
    }

    /// An export cancelled (what a cancel leaves: no listener hears of it, as in Media3).
    pub(crate) fn cancelled() -> ExportException {
        ExportException::new(ExportException::ERROR_CODE_UNSPECIFIED, "cancelled")
    }

    /// Kotlin: `getErrorCodeName(): String`
    pub fn get_error_code_name(&self) -> &'static str {
        match self.error_code {
            1001 => "ERROR_CODE_FAILED_RUNTIME_CHECK",
            2000 => "ERROR_CODE_IO_UNSPECIFIED",
            2005 => "ERROR_CODE_IO_FILE_NOT_FOUND",
            3001 => "ERROR_CODE_DECODER_INIT_FAILED",
            3002 => "ERROR_CODE_DECODING_FAILED",
            3003 => "ERROR_CODE_DECODING_FORMAT_UNSUPPORTED",
            4001 => "ERROR_CODE_ENCODER_INIT_FAILED",
            4002 => "ERROR_CODE_ENCODING_FAILED",
            4003 => "ERROR_CODE_ENCODING_FORMAT_UNSUPPORTED",
            5001 => "ERROR_CODE_VIDEO_FRAME_PROCESSING_FAILED",
            6001 => "ERROR_CODE_AUDIO_PROCESSING_FAILED",
            7001 => "ERROR_CODE_MUXING_FAILED",
            _ => "ERROR_CODE_UNSPECIFIED",
        }
    }
}

/// Media3's `Transformer.Listener`: an export's end (on the UI thread).
pub trait Listener {
    /// Kotlin: `onCompleted(composition: Composition, exportResult: ExportResult)`
    fn on_completed(&self, _composition: &Composition, _export_result: &ExportResult) {}
    /// Kotlin: `onError(composition: Composition, exportResult: ExportResult, exportException: ExportException)`
    fn on_error(&self, _composition: &Composition, _export_result: &ExportResult, _export_exception: &ExportException) {
    }
    /// Something asked for couldn't be done and something else was (HDR tone mapped where the device can't encode
    /// it, another encoder's format): before the end.
    fn on_fallback_applied(&self, _composition: &Composition, _reason: &str) {}
}

/// A listener of closures (for Kotlin's `object : Transformer.Listener { … }`).
#[derive(Default)]
pub struct ListenerFns {
    pub on_completed: Option<Box<dyn Fn(&Composition, &ExportResult)>>,
    pub on_error: Option<Box<dyn Fn(&Composition, &ExportResult, &ExportException)>>,
    pub on_fallback_applied: Option<Box<dyn Fn(&Composition, &str)>>,
}

impl Listener for ListenerFns {
    fn on_completed(&self, c: &Composition, r: &ExportResult) {
        if let Some(f) = &self.on_completed {
            f(c, r);
        }
    }
    fn on_error(&self, c: &Composition, r: &ExportResult, e: &ExportException) {
        if let Some(f) = &self.on_error {
            f(c, r, e);
        }
    }
    fn on_fallback_applied(&self, c: &Composition, reason: &str) {
        if let Some(f) = &self.on_fallback_applied {
            f(c, reason);
        }
    }
}

/// Media3's `Transformer.PROGRESS_STATE_*`.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum ProgressState {
    /// No export running.
    NotStarted,
    /// Running, its progress not known yet.
    WaitingForAvailability,
    /// Running, its progress in the holder.
    Available,
    /// Running, no progress to tell.
    Unavailable,
}

/// Media3's `ProgressHolder`.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct ProgressHolder {
    /// 0..100.
    pub progress: i32,
}

/// What a finished export hands the UI thread.
type Outcome = (Result<ExportResult, ExportException>, Vec<String>);

#[derive(Default)]
struct Slot {
    outcome: Option<Outcome>,
    waker: Option<Waker>,
}

struct Running {
    composition: Composition,
    cancel: Arc<AtomicBool>,
    progress: Arc<AtomicI32>,
    slot: Arc<(Mutex<Slot>, Condvar)>,
    /// Told the listeners already (a coroutine of the main dispatcher's, or a wait).
    delivered: Rc<std::cell::Cell<bool>>,
}

struct Inner {
    listeners: RefCell<Vec<Rc<dyn Listener>>>,
    video_mime: Option<String>,
    audio_mime: Option<String>,
    platform: Option<Arc<dyn ExportPlatform>>,
    renderer: RendererFactory,
    muxer: Option<Rc<dyn MuxerFactory>>,
    running: RefCell<Option<Running>>,
}

/// Media3's `Transformer`.
#[derive(Clone)]
pub struct Transformer(Rc<Inner>);

/// Media3's `Transformer.Builder`.
pub struct TransformerBuilder {
    listeners: Vec<Rc<dyn Listener>>,
    video_mime: Option<String>,
    audio_mime: Option<String>,
    platform: Option<Arc<dyn ExportPlatform>>,
    renderer: Option<RendererFactory>,
    muxer: Option<Rc<dyn MuxerFactory>>,
}

/// Media3's `MimeTypes.VIDEO_H264`.
pub const VIDEO_H264: &str = "video/avc";
/// Media3's `MimeTypes.VIDEO_H265`.
pub const VIDEO_H265: &str = "video/hevc";
/// Media3's `MimeTypes.AUDIO_AAC`.
pub const AUDIO_AAC: &str = "audio/mp4a-latm";
/// Media3's `MimeTypes.AUDIO_OPUS` (Opus in MP4: where the device has no AAC encoder, or asked for).
pub const AUDIO_OPUS: &str = "audio/opus";

/// The formats an export may be written in, in the order they are reported.
const OUTPUT_MIME_TYPES: [&str; 4] = [VIDEO_H264, VIDEO_H265, AUDIO_AAC, AUDIO_OPUS];

/// The formats `platform` encodes (none without one).
pub(crate) fn output_mime_types(platform: Option<&dyn ExportPlatform>) -> Vec<String> {
    let Some(p) = platform else { return Vec::new() };
    OUTPUT_MIME_TYPES.iter().filter(|m| p.can_encode(m, false)).map(|m| m.to_string()).collect()
}

/// Whether `platform` can export: a video format and a sound format it encodes.
pub(crate) fn exports(platform: Option<&dyn ExportPlatform>) -> bool {
    let types = output_mime_types(platform);
    types.iter().any(|m| m.starts_with("video/")) && types.iter().any(|m| m.starts_with("audio/"))
}

impl Transformer {
    /// Whether this device can export: its platform has an export backend (Android's MediaCodec, Linux's GStreamer,
    /// …) and it encodes a video format (H.264 or HEVC) and a sound format (AAC or Opus) into MP4. KompozR's (Media3
    /// asks MediaCodecList, `EncoderUtil.getSupportedEncoders`): an app shows its export where this is true. The
    /// first call may probe the system's encoders (on Linux, GStreamer's registry and each encoder started once):
    /// ask it off the UI thread, or once early. The pictures are drawn by KompozR's GPU renderer, which needs a GPU
    /// device (a software one, lavapipe or llvmpipe, does).
    pub fn is_supported() -> bool {
        exports(export_platform().as_deref())
    }

    /// The formats this device can export to, Media3's MIME types (`video/avc`, `video/hevc`, `audio/mp4a-latm`,
    /// `audio/opus`), video ones first; empty where the platform can't export
    /// ([`set_video_mime_type`](TransformerBuilder::set_video_mime_type) and
    /// [`set_audio_mime_type`](TransformerBuilder::set_audio_mime_type) take one of them; another falls back to the
    /// other format of its kind, said by `on_fallback_applied`). KompozR's, as [`is_supported`](Self::is_supported).
    pub fn supported_output_mime_types() -> Vec<String> {
        output_mime_types(export_platform().as_deref())
    }

    /// Whether this device can keep HDR in an export (HEVC Main 10, PQ or HLG): where it can't, HDR is tone mapped to
    /// SDR (`on_fallback_applied` says so). KompozR's, as [`is_supported`](Self::is_supported).
    pub fn is_hdr_output_supported() -> bool {
        export_platform().is_some_and(|p| p.can_encode(VIDEO_H265, true))
    }

    /// Kotlin: `Transformer.Builder(context: Context)` (no context: KompozR's platform is the app's).
    #[allow(non_snake_case)]
    pub fn Builder() -> TransformerBuilder {
        TransformerBuilder {
            listeners: Vec::new(),
            video_mime: None,
            audio_mime: None,
            platform: None,
            renderer: None,
            muxer: None,
        }
    }

    /// Kotlin: `addListener(listener: Transformer.Listener)`
    pub fn add_listener(&self, listener: Rc<dyn Listener>) {
        self.0.listeners.borrow_mut().push(listener);
    }

    /// Kotlin: `removeListener(listener: Transformer.Listener)`
    pub fn remove_listener(&self, listener: &Rc<dyn Listener>) {
        self.0.listeners.borrow_mut().retain(|l| !Rc::ptr_eq(l, listener));
    }

    /// Kotlin: `removeAllListeners()`
    pub fn remove_all_listeners(&self) {
        self.0.listeners.borrow_mut().clear();
    }

    /// Exports one item to `path`.
    ///
    /// Kotlin: `start(editedMediaItem: EditedMediaItem, path: String)`
    pub fn start_item(&self, edited_media_item: EditedMediaItem, path: impl Into<String>) {
        self.start(Composition::of_item(edited_media_item), path);
    }

    /// Exports `composition` to an MP4 file at `path` on a thread of its own (fragmented MP4, written as it goes,
    /// where the muxer factory is [`InAppFragmentedMp4Muxer`](crate::InAppFragmentedMp4Muxer)'s); the listeners
    /// hear of its end on the UI thread. Where the platform can't export yet, they hear of an error saying so.
    ///
    /// # Panics
    /// While another export of this transformer runs (Media3's IllegalStateException).
    ///
    /// Kotlin: `start(composition: Composition, path: String)`
    pub fn start(&self, composition: Composition, path: impl Into<String>) {
        self.start_output(composition, Some(path.into()), None);
    }

    /// Exports `composition` as fragmented MP4 to `output_stream`, piece by piece as it is made: the initialization
    /// segment, then each fragment, each in one `write_all` followed by a `flush` (on the export's thread), so that
    /// a server sends each at once. The fragments' duration is the muxer factory's
    /// ([`InAppFragmentedMp4Muxer::Factory`](crate::InAppFragmentedMp4Muxer::Factory)'s; another factory, or none:
    /// its default, 2 s). The stream refusing a piece (a client gone) ends the export with
    /// `ERROR_CODE_MUXING_FAILED`; [`cancel`](Self::cancel) stops it. KompozR's (Media3's Transformer writes to a
    /// path; its `FragmentedMp4Muxer` writes to an `OutputStream`).
    ///
    /// # Panics
    /// While another export of this transformer runs.
    pub fn start_to_stream(&self, composition: Composition, output_stream: impl std::io::Write + Send + 'static) {
        self.start_output(composition, None, Some(Box::new(output_stream)));
    }

    /// [`start_to_stream`](Self::start_to_stream), the same pieces written into a file at `path` too (the file a
    /// fragmented MP4 that plays as it grows). KompozR's.
    ///
    /// # Panics
    /// While another export of this transformer runs.
    pub fn start_to_file_and_stream(
        &self,
        composition: Composition,
        path: impl Into<String>,
        output_stream: impl std::io::Write + Send + 'static,
    ) {
        self.start_output(composition, Some(path.into()), Some(Box::new(output_stream)));
    }

    /// The fragments' duration (µs) the export is written in, none for an MP4 file: the muxer factory's; with a
    /// stream, fragmented whatever the factory (its default where it writes a file).
    fn fragment_duration_us(&self, streamed: bool) -> Option<i64> {
        let asked = self.0.muxer.as_ref().and_then(|m| m.fragment_duration_us());
        match asked {
            Some(d) => Some(d),
            None if streamed => InAppFragmentedMp4MuxerFactory::default().fragment_duration_us(),
            None => None,
        }
    }

    fn start_output(
        &self,
        composition: Composition,
        path: Option<String>,
        output_stream: Option<Box<dyn std::io::Write + Send>>,
    ) {
        assert!(self.0.running.borrow().is_none(), "an export is already running: cancel it or wait for its end");
        let slot: Arc<(Mutex<Slot>, Condvar)> = Arc::default();
        let (cancel, progress) = (Arc::new(AtomicBool::new(false)), Arc::new(AtomicI32::new(-1)));
        let platform = self.0.platform.clone().or_else(export_platform);
        let fragment_duration_us = self.fragment_duration_us(output_stream.is_some());
        let job = platform.map(|platform| Job {
            composition: composition.clone(),
            path,
            output_stream: Mutex::new(output_stream),
            fragment_duration_us,
            video_mime: self.0.video_mime.clone(),
            audio_mime: self.0.audio_mime.clone(),
            platform,
            renderer: self.0.renderer.clone(),
            cancel: cancel.clone(),
            progress: progress.clone(),
            fallbacks: Arc::default(),
        });
        let finished = slot.clone();
        let hand = move |outcome: Outcome| {
            let (lock, ready) = &*finished;
            let waker = {
                let mut s = lock.lock().unwrap_or_else(|e| e.into_inner());
                s.outcome = Some(outcome);
                s.waker.take()
            };
            ready.notify_all();
            if let Some(w) = waker {
                w.wake();
            }
        };
        match job {
            Some(job) => {
                let spawned = std::thread::Builder::new().name("kompoz-transformer".into()).spawn(move || {
                    let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| pipeline::run(&job)))
                        .unwrap_or_else(|_| {
                            Err(ExportException::new(
                                ExportException::ERROR_CODE_FAILED_RUNTIME_CHECK,
                                "the export panicked",
                            ))
                        });
                    let fallbacks = std::mem::take(&mut *job.fallbacks.lock().unwrap_or_else(|e| e.into_inner()));
                    hand((result, fallbacks));
                });
                if let Err(e) = spawned {
                    slot.0.lock().unwrap_or_else(|e| e.into_inner()).outcome = Some((
                        Err(ExportException::new(
                            ExportException::ERROR_CODE_UNSPECIFIED,
                            format!("no export thread: {e}"),
                        )),
                        Vec::new(),
                    ));
                }
            }
            None => hand((
                Err(ExportException::new(
                    ExportException::ERROR_CODE_ENCODING_FORMAT_UNSUPPORTED,
                    "this platform has no media export (`Transformer::is_supported()` says where there is one)",
                )),
                Vec::new(),
            )),
        }
        let delivered = Rc::new(std::cell::Cell::new(false));
        *self.0.running.borrow_mut() =
            Some(Running { composition, cancel, progress, slot: slot.clone(), delivered: delivered.clone() });
        // Its end told on the UI thread by a coroutine of its main dispatcher (none: by `wait_for_completion`).
        if let Some(dispatcher) = kompoz_coroutines::Dispatcher::try_main() {
            let this = Rc::downgrade(&self.0);
            let scope = kompoz_coroutines::CoroutineScope::new(&dispatcher);
            scope.launch(async move {
                let outcome = std::future::poll_fn(|cx| {
                    let mut s = slot.0.lock().unwrap_or_else(|e| e.into_inner());
                    match s.outcome.take() {
                        Some(o) => std::task::Poll::Ready(o),
                        None => {
                            s.waker = Some(cx.waker().clone());
                            std::task::Poll::Pending
                        }
                    }
                })
                .await;
                if let Some(inner) = this.upgrade()
                    && !delivered.get()
                {
                    Transformer(inner).deliver(outcome);
                }
            });
        }
    }

    /// Waits on this thread for the running export's end and tells the listeners here (KompozR's, for code without
    /// a UI thread's dispatcher: a command-line tool, a test). Nothing running: returns at once.
    pub fn wait_for_completion(&self) {
        let slot = match self.0.running.borrow().as_ref() {
            Some(r) if !r.delivered.get() => r.slot.clone(),
            _ => return,
        };
        let outcome = {
            let (lock, ready) = &*slot;
            let mut s = lock.lock().unwrap_or_else(|e| e.into_inner());
            loop {
                if let Some(o) = s.outcome.take() {
                    break o;
                }
                s = ready.wait(s).unwrap_or_else(|e| e.into_inner());
            }
        };
        self.deliver(outcome);
    }

    fn deliver(&self, (result, fallbacks): Outcome) {
        let Some(running) = self.0.running.borrow_mut().take() else { return };
        running.delivered.set(true);
        if running.cancel.load(Ordering::Relaxed) {
            return; // (cancelled: no listener hears of it)
        }
        let listeners = self.0.listeners.borrow().clone();
        for reason in &fallbacks {
            for l in &listeners {
                l.on_fallback_applied(&running.composition, reason);
            }
        }
        match result {
            Ok(r) => listeners.iter().for_each(|l| l.on_completed(&running.composition, &r)),
            Err(e) => listeners.iter().for_each(|l| l.on_error(&running.composition, &ExportResult::default(), &e)),
        }
    }

    /// The running export's progress into `holder` (0..100), and what it is.
    ///
    /// Kotlin: `getProgress(progressHolder: ProgressHolder): Int`
    pub fn get_progress(&self, progress_holder: &mut ProgressHolder) -> ProgressState {
        match self.0.running.borrow().as_ref() {
            None => ProgressState::NotStarted,
            Some(r) => match r.progress.load(Ordering::Relaxed) {
                p if p < 0 => ProgressState::WaitingForAvailability,
                p => {
                    progress_holder.progress = p.min(100);
                    ProgressState::Available
                }
            },
        }
    }

    /// Stops the running export (its file deleted); no listener hears of it.
    ///
    /// Kotlin: `cancel()`
    pub fn cancel(&self) {
        if let Some(r) = self.0.running.borrow_mut().take() {
            r.cancel.store(true, Ordering::Relaxed);
            r.delivered.set(true);
        }
    }

    /// Whether an export is running.
    pub fn is_running(&self) -> bool {
        self.0.running.borrow().is_some()
    }
}

impl TransformerBuilder {
    /// Kotlin: `addListener(listener: Transformer.Listener)`
    pub fn add_listener(mut self, listener: Rc<dyn Listener>) -> Self {
        self.listeners.push(listener);
        self
    }
    /// The video's format: `video/avc` (H.264, the default) or `video/hevc` (H.265; HDR is always HEVC).
    ///
    /// Kotlin: `setVideoMimeType(videoMimeType: String)`
    pub fn set_video_mime_type(mut self, video_mime_type: impl Into<String>) -> Self {
        self.video_mime = Some(video_mime_type.into());
        self
    }
    /// Kotlin: `setAudioMimeType(audioMimeType: String)`
    pub fn set_audio_mime_type(mut self, audio_mime_type: impl Into<String>) -> Self {
        self.audio_mime = Some(audio_mime_type.into());
        self
    }
    /// The platform's side to export with (KompozR's: the app's platform's by default; a test's own).
    pub fn set_export_platform(mut self, platform: Arc<dyn ExportPlatform>) -> Self {
        self.platform = Some(platform);
        self
    }
    /// What writes the export: [`InAppMp4Muxer::Factory()`](crate::InAppMp4Muxer::Factory), an MP4 file (the
    /// default), or [`InAppFragmentedMp4Muxer::Factory(…)`](crate::InAppFragmentedMp4Muxer::Factory), fragmented MP4
    /// written as the export goes.
    ///
    /// Kotlin: `setMuxerFactory(muxerFactory: Muxer.Factory)`
    pub fn set_muxer_factory(mut self, muxer_factory: impl MuxerFactory + 'static) -> Self {
        self.muxer = Some(Rc::new(muxer_factory));
        self
    }
    /// What draws the pictures (KompozR's: the GPU's by default; a test's own).
    pub fn set_frame_renderer(mut self, renderer: RendererFactory) -> Self {
        self.renderer = Some(renderer);
        self
    }
    pub fn build(self) -> Transformer {
        Transformer(Rc::new(Inner {
            listeners: RefCell::new(self.listeners),
            video_mime: self.video_mime,
            audio_mime: self.audio_mime,
            platform: self.platform,
            renderer: self.renderer.unwrap_or_else(pipeline::gpu_renderer),
            muxer: self.muxer,
            running: RefCell::new(None),
        }))
    }
}
