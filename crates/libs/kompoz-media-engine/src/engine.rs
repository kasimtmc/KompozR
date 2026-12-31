//! The platform's side of the media player (Nucleus's `PlaybackEngine` / `PlaybackSession` / `SessionListener`):
//! one session per opened source.
//!
//! Every behaviour of the player lives in [`MediaPlaybackState`](crate::MediaPlaybackState), once for all platforms
//! (Nucleus's "Contract"): a platform only turns its commands into its engine's calls and reports what the engine did
//! through the session's [`SessionListener`] — no state of its own beyond what the engine needs, no clamping, no
//! end-of-media policy.
//!
//! Threading: the state calls a session on the UI thread, from its serialized queue, one call at a time, never after
//! [`PlaybackSession::release`]. A session may report from any thread (the engine's streaming and bus threads), at
//! any time until `release` returns: what it reports is queued for the state, which handles it on the UI thread in
//! the order it was reported (events of a session released or replaced meanwhile are dropped there). Frames go to the
//! surface the same way: a session hands each one to its [`VideoOutput`] from the thread that decoded it, under the
//! output's lock (what the UI thread reads after the lock is what the decoding thread wrote before it: no torn or
//! early frame), and wakes the surface.
//!
//! The platform sets its engine maker as it starts ([`set_platform_playback_engine_factory`]: kompoz-media's, one per
//! platform, the process's — every thread's engine, a worker's as the UI thread's); a test sets its thread's own
//! ([`set_playback_engine_factory`], [`crate::test_engine`]). Without either, see [`make_playback_engine`].

use crate::probe::ProbeOutcome;
use crate::types::{
    AudioMode, CacheConfig, EqualizerBand, MediaTrack, PlaybackStats, SeekMode, TimedMetadata, TrackType,
};
pub use kompoz_video::GpuVideoFrame;
use parking_lot::Mutex;
use std::cell::RefCell;
use std::collections::{BTreeMap, VecDeque};
use std::future::Future;
use std::ops::RangeInclusive;
use std::pin::Pin;
use std::rc::Rc;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, RwLock};
use std::task::{Poll, Waker};

/// What the media turned out to be, reported once by [`SessionListener::on_ready`] (Nucleus's `MediaInfo`).
#[derive(Clone, Debug, PartialEq)]
pub struct MediaInfo {
    /// Duration in milliseconds; 0 when unknown or unbounded (live streams).
    pub duration_ms: i64,
    /// The picture's size as it is shown: turned as the stream says, its pixels' aspect ratio applied (a 1440 × 1080
    /// anamorphic picture of pixels 4:3 wide is 1920 × 1080); 0 × 0 without one.
    pub width: i32,
    pub height: i32,
    pub has_video: bool,
    pub has_audio: bool,
    pub title: Option<String>,
    pub mime_type: Option<String>,
    pub bitrate: Option<i64>,
    pub frame_rate: Option<f32>,
    pub audio_channels: Option<i32>,
    pub audio_sample_rate: Option<i32>,
    /// (stage 20) Whether a seek can go anywhere in it (Media3's `isCurrentMediaItemSeekable`): false for a stream
    /// read as it arrives (a live stream served as one progressive file, of no known length and no byte ranges:
    /// Media3's unseekable `SeekMap`), which the state then doesn't seek in; a live stream's window is
    /// [`PlaybackSession::seekable_ms`]'s.
    pub seekable: bool,
}

impl MediaInfo {
    /// A media of `duration_ms` and a picture of `width` × `height` (none: 0 × 0), with sound, nothing else known.
    pub fn new(duration_ms: i64, width: i32, height: i32) -> MediaInfo {
        MediaInfo {
            duration_ms,
            width,
            height,
            has_video: width > 0 && height > 0,
            has_audio: true,
            title: None,
            mime_type: None,
            bitrate: None,
            frame_rate: None,
            audio_channels: None,
            audio_sample_rate: None,
            seekable: true,
        }
    }
}

/// The categories every engine maps its failures to (Nucleus's `SessionErrorKind`): those of
/// [`VideoPlayerError`](crate::VideoPlayerError).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum SessionErrorKind {
    Source,
    Network,
    Codec,
    Unknown,
}

/// Whether a media can't be played for its sound (the Android engines' common rule): it has sound tracks, none of
/// them `playable` (DTS on a device without its decoder), and no picture is shown (a sound-only media, a session
/// opened for its sound only, or a picture no decoder shows). Then the session fails with
/// [`SessionErrorKind::Codec`] and this message, naming the tracks' formats; where a picture plays, it plays, its
/// sound tracks listed as not playable. `picture` is whether the session shows pictures at all.
pub fn unplayable_sound(tracks: &[MediaTrack], picture: bool) -> Option<String> {
    let sound: Vec<&MediaTrack> = tracks.iter().filter(|t| t.r#type == TrackType::AUDIO).collect();
    if sound.is_empty() || sound.iter().any(|t| t.playable) {
        return None;
    }
    if picture && tracks.iter().any(|t| t.r#type == TrackType::VIDEO && t.playable) {
        return None;
    }
    let mut formats: Vec<&str> = Vec::new();
    for t in &sound {
        let format = t.sample_mime_type.as_deref().unwrap_or("an unknown format");
        if !formats.contains(&format) {
            formats.push(format);
        }
    }
    Some(format!("format not supported: this device has no decoder for the media's sound ({})", formats.join(", ")))
}

/// What a session reports (each of [`SessionListener`]'s calls).
#[derive(Clone, Debug, PartialEq)]
pub enum SessionEvent {
    Ready(MediaInfo),
    Buffering(bool),
    SeekCompleted(i64),
    Ended,
    ItemTransition(MediaInfo),
    /// (stage 20) The media changed as it plays (an edit previewed: its length, its picture's size).
    MediaInfoChanged(MediaInfo),
    Tracks(Vec<MediaTrack>),
    Cues(Vec<String>),
    TimedMetadata(TimedMetadata),
    Looped,
    PausedByEngine,
    VideoSize(i32, i32),
    /// (stage 19) The system's picture-in-picture of the session's video opened or closed (the user's close too).
    PictureInPicture(bool),
    Error(SessionErrorKind, String),
}

/// What waits for the state's serialized queue: a call of its own, or a session's event.
pub(crate) enum Job {
    Post(u64),
    Event { listener: u64, generation: u64, event: SessionEvent },
}

/// The state's serialized queue (Nucleus's serial dispatcher): its own calls and its sessions' events, in the order
/// they came, run by one coroutine on the UI thread (woken from any thread).
#[derive(Default)]
pub(crate) struct SerialQueue {
    inner: Mutex<SerialInner>,
}

#[derive(Default)]
struct SerialInner {
    jobs: VecDeque<Job>,
    waker: Option<Waker>,
    closed: bool,
}

impl SerialQueue {
    pub(crate) fn push(&self, job: Job) {
        self.push_all([job]);
    }

    /// `jobs` queued together, in their order: nothing another thread queues comes between them.
    pub(crate) fn push_all(&self, jobs: impl IntoIterator<Item = Job>) {
        let waker = {
            let mut q = self.inner.lock();
            if q.closed {
                return;
            }
            q.jobs.extend(jobs);
            q.waker.take()
        };
        if let Some(w) = waker {
            w.wake();
        }
    }

    /// The next job, or pending (woken when one comes).
    pub(crate) fn poll_next(&self, waker: &Waker) -> Poll<Job> {
        let mut q = self.inner.lock();
        match q.jobs.pop_front() {
            Some(job) => Poll::Ready(job),
            None => {
                q.waker = Some(waker.clone());
                Poll::Pending
            }
        }
    }

    /// Nothing is queued any more (the state was disposed of).
    pub(crate) fn close(&self) {
        let mut q = self.inner.lock();
        q.closed = true;
        q.jobs.clear();
        q.waker = None;
    }
}

/// Where a session reports what its engine did (Nucleus's `SessionListener`): callable from any thread, cheap to
/// clone. Its events reach the state on the UI thread, in the order they were reported.
#[derive(Clone)]
pub struct SessionListener {
    id: u64,
    generation: u64,
    queue: Arc<SerialQueue>,
}

static NEXT_LISTENER: AtomicU64 = AtomicU64::new(1);

impl SessionListener {
    pub(crate) fn new(generation: u64, queue: Arc<SerialQueue>) -> SessionListener {
        SessionListener { id: NEXT_LISTENER.fetch_add(1, Ordering::Relaxed), generation, queue }
    }

    pub(crate) fn id(&self) -> u64 {
        self.id
    }

    /// Reports `event`.
    pub fn send(&self, event: SessionEvent) {
        self.queue.push(Job::Event { listener: self.id, generation: self.generation, event });
    }

    /// The source is open and playable; reported once, before any other event but an error and its tracks, which
    /// come first (as ExoPlayer's onTracksChanged before STATE_READY: the state ready knows them). An engine that
    /// knows its tracks as it gets ready reports both with [`SessionListener::on_tracks_and_ready`].
    pub fn on_ready(&self, info: MediaInfo) {
        self.send(SessionEvent::Ready(info));
    }
    /// The media's tracks, then the source open and playable ([`SessionListener::on_tracks`], then
    /// [`SessionListener::on_ready`]), queued together: nothing reported from another thread comes between them, and
    /// the state on the UI thread is never ready without them (ExoPlayer's onTracksChanged before STATE_READY).
    pub fn on_tracks_and_ready(&self, tracks: Vec<MediaTrack>, info: MediaInfo) {
        let job = |event| Job::Event { listener: self.id, generation: self.generation, event };
        self.queue.push_all([job(SessionEvent::Tracks(tracks)), job(SessionEvent::Ready(info))]);
    }
    /// The engine stalls for data (`true`) or resumed (`false`).
    pub fn on_buffering(&self, buffering: bool) {
        self.send(SessionEvent::Buffering(buffering));
    }
    /// A [`PlaybackSession::seek_to`] finished, landing at `position_ms`. A burst of seeks may be answered by one
    /// completion for the last one: one completion ends them all.
    pub fn on_seek_completed(&self, position_ms: i64) {
        self.send(SessionEvent::SeekCompleted(position_ms));
    }
    /// Playback reached the end of the media (never while a native loop is on).
    pub fn on_ended(&self) {
        self.send(SessionEvent::Ended);
    }
    /// The source [`PlaybackSession::queue_next`] queued started, described by `info`.
    pub fn on_item_transition(&self, info: MediaInfo) {
        self.send(SessionEvent::ItemTransition(info));
    }
    /// (stage 20) The media itself changed while it is open, its position kept (Media3's `onTimelineChanged` of a
    /// timeline edited: a composition previewed by a `CompositionPlayer` set anew, its length or its picture's size
    /// another): the state's duration, size and metadata follow, its position clamped to the new length.
    pub fn on_media_info_changed(&self, info: MediaInfo) {
        self.send(SessionEvent::MediaInfoChanged(info));
    }
    /// The media's tracks, or which of them play, changed.
    pub fn on_tracks(&self, tracks: Vec<MediaTrack>) {
        self.send(SessionEvent::Tracks(tracks));
    }
    /// The text of the selected subtitle track showing now; empty between cues.
    pub fn on_cues(&self, cues: Vec<String>) {
        self.send(SessionEvent::Cues(cues));
    }
    /// Playback reached a timed metadata event of the stream.
    pub fn on_timed_metadata(&self, metadata: TimedMetadata) {
        self.send(SessionEvent::TimedMetadata(metadata));
    }
    /// A native loop wrapped back to the start (see [`PlaybackSession::loops_natively`]).
    pub fn on_looped(&self) {
        self.send(SessionEvent::Looped);
    }
    /// The engine paused on its own (audio focus lost, headphones unplugged), not for a pause asked of it nor at the
    /// end of the media.
    pub fn on_paused_by_engine(&self) {
        self.send(SessionEvent::PausedByEngine);
    }
    /// The video's size as shown (as [`MediaInfo`]'s) changed after it was ready (an adaptive stream's variant of
    /// another size or shape, rotation).
    pub fn on_video_size(&self, width: i32, height: i32) {
        self.send(SessionEvent::VideoSize(width, height));
    }
    /// (stage 19) The system's picture-in-picture of the video opened or closed (see
    /// [`PlaybackSession::set_picture_in_picture`]), by the app or by the user.
    pub fn on_picture_in_picture(&self, active: bool) {
        self.send(SessionEvent::PictureInPicture(active));
    }
    /// A failure, before or after it was ready: the session is unusable afterwards.
    pub fn on_error(&self, kind: SessionErrorKind, message: impl Into<String>) {
        self.send(SessionEvent::Error(kind, message.into()));
    }
}

/// A decoded picture: straight RGBA, 8 bits a channel, rows of `width * 4` bytes, the top row first, turned as the
/// stream says; its pixels `pixel_aspect_ratio` times as wide as they are high (anamorphic video: a 1440 × 1080
/// picture of pixels 4:3 wide is shown 1920 × 1080; 1 for square ones), so it is shown
/// [`display_width`](VideoFrame::display_width) × `height` — what a surface scales, and the size the session reports.
/// Engines hand a picture as it is stored and say how wide its pixels are (GStreamer's caps, a pixel buffer's
/// attachment) rather than stretching each one on the CPU: the surface's drawing scales it on the GPU anyway.
#[derive(Clone, PartialEq)]
pub struct VideoFrame {
    pub width: i32,
    pub height: i32,
    pub rgba: Vec<u8>,
    /// How many times as wide as high its pixels are shown (positive; 1: square pixels).
    pub pixel_aspect_ratio: f32,
}

impl VideoFrame {
    /// A picture of square pixels.
    pub fn new(width: i32, height: i32, rgba: Vec<u8>) -> VideoFrame {
        VideoFrame { width, height, rgba, pixel_aspect_ratio: 1.0 }
    }

    /// The width it is shown at: its stored width stretched by its pixels' aspect ratio.
    pub fn display_width(&self) -> i32 {
        display_width(self.width, self.pixel_aspect_ratio)
    }
}

/// `width` stored pixels, each `pixel_aspect_ratio` times as wide as high, as wide as they are shown (rounded, at
/// least 1 when `width` is; `width` itself for a ratio that isn't a positive number).
pub fn display_width(width: i32, pixel_aspect_ratio: f32) -> i32 {
    if width <= 0 || !(pixel_aspect_ratio.is_finite() && pixel_aspect_ratio > 0.0) || pixel_aspect_ratio == 1.0 {
        return width;
    }
    ((width as f64 * pixel_aspect_ratio as f64).round() as i32).max(1)
}

impl std::fmt::Debug for VideoFrame {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        if self.pixel_aspect_ratio == 1.0 {
            write!(f, "VideoFrame({}x{})", self.width, self.height)
        } else {
            write!(f, "VideoFrame({}x{}, pixels {}:1)", self.width, self.height, self.pixel_aspect_ratio)
        }
    }
}

/// A surface of the system's own a session can show its video in ([`PlaybackSession::set_native_surface`]), under
/// the window's content (a native layer: kompoz-ui's `NativeLayer`), valid while it lives. (stage 18) The surface
/// has the picture's shape as the app lays it out (its content scale applied, cut by the box it is in): the video
/// fills it, stretched to it. A picture stored turned (its container's display matrix, rotation tag) is shown turned
/// upright in it, as its frames drawn as content are: the surface has the shape of the turned picture (the size the
/// session reports), and a [`PicturePart`] is a part of the turned picture.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NativeVideoSurface {
    /// Android's `android.view.Surface` (a SurfaceView's: the raw `jobject` of a reference).
    Android { surface: usize },
    /// A Wayland surface (libwayland's display, the `wl_surface *`), `width` × `height` points: the video drawn
    /// in its own subsurfaces of it, filling it. (stage 18) The surface is cut to the part of the picture that shows
    /// (a subsurface isn't cut by its parent): `part` says which, the rest of the picture cut away before it shows.
    Wayland { display: usize, surface: usize, width: i32, height: i32, part: PicturePart },
    /// A Core Animation layer (`CALayer *`): the video's layer added to it, filling it.
    AppKit { layer: usize },
    /// A DirectComposition visual (`IDCompositionVisual2 *`, committed by the `IDCompositionDesktopDevice *`),
    /// `width` × `height` px: its content a swapchain of the engine's the video is presented into, filling it.
    DirectComposition { device: usize, visual: usize, width: i32, height: i32 },
    /// An element of the web page (its id in the glue): the video element shown in it, filling it.
    Web { element: u32 },
    /// An X11 window (its XID), `width` × `height` px: the video drawn into it by an X video sink, filling it.
    X11 { window: u64, width: i32, height: i32 },
}

/// (stage 18) The part of a picture a surface cut to what shows holds: the picture `width` × `height` px as laid out,
/// its part from (`left`, `top`) to (`right`, `bottom`) shown (the whole: `(0, 0, width, height)`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub struct PicturePart {
    pub width: i32,
    pub height: i32,
    pub left: i32,
    pub top: i32,
    pub right: i32,
    pub bottom: i32,
}

impl PicturePart {
    /// All of a `width` × `height` picture.
    pub fn whole(width: i32, height: i32) -> PicturePart {
        PicturePart { width, height, left: 0, top: 0, right: width, bottom: height }
    }

    /// Whether all of it shows (or it says nothing: no size).
    pub fn is_whole(&self) -> bool {
        self.width <= 0
            || self.height <= 0
            || (self.left <= 0 && self.top <= 0 && self.right >= self.width && self.bottom >= self.height)
    }

    /// What is cut from a picture stored `stored_width` × `stored_height` px so that this part is left (the part
    /// scaled to the stored pixels): left, top, right, bottom px, none below 0, a pixel left at least.
    pub fn cut_of(&self, stored_width: i32, stored_height: i32) -> (i32, i32, i32, i32) {
        if self.is_whole() || stored_width <= 0 || stored_height <= 0 {
            return (0, 0, 0, 0);
        }
        let along = |a: i32, b: i32, size: i32, stored: i32| {
            let k = f64::from(stored) / f64::from(size);
            let first = ((f64::from(a.clamp(0, size)) * k).round() as i32).clamp(0, stored - 1);
            let last = ((f64::from(b.clamp(0, size)) * k).round() as i32).clamp(first + 1, stored);
            (first, stored - last)
        };
        let (left, right) = along(self.left, self.right, self.width, stored_width);
        let (top, bottom) = along(self.top, self.bottom, self.height, stored_height);
        (left, top, right, bottom)
    }

    /// (stage 18) What is cut from a picture stored `stored_width` × `stored_height` px that is shown turned —
    /// `quarter_turns` clockwise, `mirrored` (left to right) before it is turned: GStreamer's `image-orientation`
    /// tags' meaning — when the cut comes before the turn (a sink turning what it is given): the part of the turned
    /// picture this is, as the margins of the stored picture (left, top, right, bottom px; [`cut_of`](Self::cut_of)
    /// of the turned picture, turned back).
    pub fn cut_of_turned(
        &self,
        stored_width: i32,
        stored_height: i32,
        quarter_turns: i32,
        mirrored: bool,
    ) -> (i32, i32, i32, i32) {
        let turns = quarter_turns.rem_euclid(4);
        let (w, h) = if turns & 1 == 1 { (stored_height, stored_width) } else { (stored_width, stored_height) };
        let mut cut = self.cut_of(w, h);
        // (a clockwise quarter turn takes the stored left margin to the top, the top to the right, the right to the
        // bottom, the bottom to the left: each undone)
        for _ in 0..turns {
            let (left, top, right, bottom) = cut;
            cut = (top, right, bottom, left);
        }
        if mirrored {
            let (left, top, right, bottom) = cut;
            cut = (right, top, left, bottom);
        }
        cut
    }
}

/// What an output was handed since it was last looked at ([`VideoOutput::take_change`]).
#[derive(Clone, Debug, PartialEq)]
pub enum OutputChange {
    /// A decoded picture, its pixels.
    Frame(VideoFrame),
    /// A decoder's frame the renderer converts on the GPU (its buffer imported where it is: [`GpuVideoFrame`]): the
    /// normal way of every platform's engine; [`Frame`](OutputChange::Frame)'s pixels are only a fallback's.
    Video(Arc<GpuVideoFrame>),
    /// No picture any more (the session released).
    Cleared,
}

#[derive(Default)]
struct OutputSlot {
    change: Option<OutputChange>,
    /// (stage 17 V8) The colour transform asked for, and its LUT as made for frames of the transfer it was made for.
    transform: kompoz_video::ColorTransform,
    /// (stage 18) The look of the video effects (their colours baked into a table) applied after the transform.
    look: Option<kompoz_video::VideoLook>,
    resolved: Option<(kompoz_video::ColorTransfer, Option<Arc<kompoz_video::VideoLut>>)>,
    /// The decoder's frame handed last: the picture showing now (shown again when the transform changes; (stage 19)
    /// kept, so that a surface made anew while the video is paused — the page's again after picture-in-picture —
    /// shows it: no new frame would bring it). None once a frame in memory came or the picture went.
    last_video: Option<Arc<GpuVideoFrame>>,
    /// (stage 20) Whether the picture showing now is a frame in memory (what a surface draws through the colour
    /// transform and the look itself: told when they change, see [`VideoOutput::show_again`]).
    memory_shown: bool,
    /// The colors of the decoder's frame published last (stage 17 V7: media3's `Format.colorInfo`).
    color: Option<kompoz_video::VideoColor>,
    /// Bumped with each frame (and when the picture goes): what a surface compares with what it showed.
    generation: u64,
    waker: Option<Waker>,
    /// (stage 18) Where the decoder's frames go instead while it is set: a platform's native layer.
    sink: Option<VideoSink>,
}

/// (stage 18) What takes a session's decoded frames instead of its output (a platform's native video layer: an
/// Android SurfaceView's), called on the thread that publishes them.
pub type VideoSink = Arc<dyn Fn(&Arc<GpuVideoFrame>) + Send + Sync>;

/// Where a session's frames go, for [`VideoPlayerSurface`] to draw (what Nucleus's `videoOutput` is on the desktop):
/// the latest frame, handed over from the decoding thread and taken on the UI thread. Clones are the same output.
#[derive(Clone, Default)]
pub struct VideoOutput(Arc<Mutex<OutputSlot>>);

impl PartialEq for VideoOutput {
    fn eq(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.0, &other.0)
    }
}

impl std::fmt::Debug for VideoOutput {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "VideoOutput({})", self.generation())
    }
}

impl VideoOutput {
    pub fn new() -> VideoOutput {
        VideoOutput::default()
    }

    /// Shows `frame` next (any thread): a frame not taken yet is replaced, only the latest counts.
    pub fn publish(&self, frame: VideoFrame) {
        self.hand(OutputChange::Frame(frame));
    }

    /// Shows a decoder's frame next (any thread), converted by the renderer on the GPU as it draws it; its buffer
    /// goes back to the decoder once no renderer needs it and a newer frame (or none: the picture gone) took its
    /// place as the one showing now (a frame not taken yet is replaced).
    pub fn publish_video(&self, frame: Arc<GpuVideoFrame>) {
        {
            let mut s = self.0.lock();
            s.color = Some(frame.color);
            s.last_video = Some(frame.clone());
        }
        self.show(frame, false);
    }

    /// `frame` to the sink, if one is set (with its LUT: the layer converts it as the renderer would), else handed
    /// to the output (`again`: the frame showing now, handed again only if nothing newer waits).
    fn show(&self, frame: Arc<GpuVideoFrame>, again: bool) {
        let sink = self.0.lock().sink.clone();
        if sink.is_some() {
            self.apply_transform(&frame);
        }
        match sink {
            // (stage 18) to the native layer alone (the frame kept while the layer holds it)
            Some(sink) => sink(&frame),
            None if again && self.0.lock().change.is_some() => {}
            None => self.hand(OutputChange::Video(frame)),
        }
    }

    /// (stage 18) The decoder's frames go to `sink` from now on (the frame showing now at once, if a surface or the
    /// sink still holds it), or to the output again (none).
    pub fn set_sink(&self, sink: Option<VideoSink>) {
        let last = {
            let mut s = self.0.lock();
            s.sink = sink;
            s.last_video.clone()
        };
        if let Some(frame) = last {
            self.show(frame, false);
        }
    }

    /// (stage 18) Whether a native layer takes the decoder's frames.
    pub fn has_sink(&self) -> bool {
        self.0.lock().sink.is_some()
    }

    /// (stage 17 V8) The colour transform applied to the decoder's frames from now on (log footage made viewable,
    /// a LUT: [`ColorTransform`](kompoz_video::ColorTransform)), the frame showing now converted again.
    pub fn set_color_transform(&self, transform: kompoz_video::ColorTransform) {
        {
            let mut s = self.0.lock();
            if s.transform == transform {
                return;
            }
            s.transform = transform;
            s.resolved = None;
        }
        self.show_again();
    }

    /// (stage 18) The look of the video effects (their colour effects baked into one table, HDR kept or tone mapped:
    /// kompoz-media-effect's `VideoEffects::look`) applied after the colour transform from now on, the frame showing
    /// now converted again (none: no look). As ExoPlayer's `setVideoEffects` shows them while it plays.
    pub fn set_look(&self, look: Option<kompoz_video::VideoLook>) {
        {
            let mut s = self.0.lock();
            if s.look == look {
                return;
            }
            s.look = look;
            s.resolved = None;
        }
        self.show_again();
    }

    /// The frame showing now handed again (drawn again: what it is drawn through changed). (stage 20) A frame in
    /// memory showing: its surfaces woken with no change (a new generation, [`take_change`](VideoOutput::take_change)
    /// none) — they hold its pixels and draw them again through the colour transform and the look as they are now
    /// ([`has_transform`](VideoOutput::has_transform), [`apply_transform`](VideoOutput::apply_transform)).
    pub fn show_again(&self) {
        let (again, waker) = {
            let mut s = self.0.lock();
            let waker = if s.last_video.is_none() && s.memory_shown {
                s.generation += 1;
                s.waker.take()
            } else {
                None
            };
            (s.last_video.clone(), waker)
        };
        if let Some(frame) = again {
            self.show(frame, true);
        }
        if let Some(w) = waker {
            w.wake();
        }
    }

    /// (stage 18) Whether its frames go through a colour transform or a look (what a native layer showing them
    /// itself has to apply: [`apply_transform`](VideoOutput::apply_transform)).
    pub fn has_transform(&self) -> bool {
        let s = self.0.lock();
        s.transform != kompoz_video::ColorTransform::None || s.look.is_some()
    }

    /// (stage 18) `frame` given the LUT of its colour transform and look, as a frame taken from it has (a native
    /// layer showing the session's frames itself; (stage 20) a surface's frame in memory, drawn through them as a
    /// decoder's is).
    pub fn apply_transform(&self, frame: &GpuVideoFrame) {
        let mut s = self.0.lock();
        let lut = VideoOutput::lut_for(&mut s, frame.color.transfer, frame.content_peak(1000.0));
        frame.set_lut(lut);
    }

    /// The colour transform applied to its frames.
    pub fn color_transform(&self) -> kompoz_video::ColorTransform {
        self.0.lock().transform.clone()
    }

    /// The transform's LUT for a frame of `transfer` (made once per transform and transfer).
    fn lut_for(
        s: &mut OutputSlot,
        transfer: kompoz_video::ColorTransfer,
        peak: f32,
    ) -> Option<Arc<kompoz_video::VideoLut>> {
        match &s.resolved {
            Some((t, lut)) if *t == transfer => lut.clone(),
            _ => {
                // (a look's table of the preview's size: 33³, as Media3's and the .cube files' usual one)
                let lut =
                    kompoz_video::resolve_with_look(&s.transform, s.look.as_ref(), transfer, 33, peak).map(Arc::new);
                s.resolved = Some((transfer, lut.clone()));
                lut
            }
        }
    }

    /// What the video's colors are, as its last decoder's frame said (media3's `Format.colorInfo`: matrix, range,
    /// transfer, primaries, HDR metadata); none before one came (or for frames in memory, SDR's).
    pub fn video_color(&self) -> Option<kompoz_video::VideoColor> {
        self.0.lock().color
    }

    /// Whether the video is HDR (PQ, HLG, scRGB), as its last frame said.
    pub fn is_hdr(&self) -> bool {
        self.video_color().is_some_and(|c| c.is_hdr())
    }

    /// No picture any more (a session released).
    pub fn clear(&self) {
        self.hand(OutputChange::Cleared);
    }

    fn hand(&self, change: OutputChange) {
        let waker = {
            let mut s = self.0.lock();
            if !matches!(change, OutputChange::Video(_)) {
                // (no decoder's frame showing now: a frame in memory is, or nothing)
                s.last_video = None;
            }
            s.memory_shown = matches!(change, OutputChange::Frame(_));
            s.change = Some(change);
            s.generation += 1;
            s.waker.take()
        };
        if let Some(w) = waker {
            w.wake();
        }
    }

    /// How many frames (and clears) it has had.
    pub fn generation(&self) -> u64 {
        self.0.lock().generation
    }

    /// Ready with the generation once it is past `seen`; pending (`waker` woken then) until it is.
    pub fn poll_change(&self, seen: u64, waker: &Waker) -> Poll<u64> {
        let mut s = self.0.lock();
        if s.generation != seen {
            Poll::Ready(s.generation)
        } else {
            s.waker = Some(waker.clone());
            Poll::Pending
        }
    }

    /// The frame published last that wasn't taken yet (its pixels; not a decoder's frame for the GPU).
    pub fn take_frame(&self) -> Option<VideoFrame> {
        let mut s = self.0.lock();
        match s.change.take() {
            Some(OutputChange::Frame(frame)) => Some(frame),
            other => {
                s.change = other;
                None
            }
        }
    }

    /// What it was handed last and wasn't taken yet: a frame, a decoder's frame for the GPU, or no picture any more.
    pub fn take_change(&self) -> Option<OutputChange> {
        let mut s = self.0.lock();
        let change = s.change.take();
        if let Some(OutputChange::Video(frame)) = &change {
            // (the transform's LUT goes with the frame to the renderer)
            let lut = VideoOutput::lut_for(&mut s, frame.color.transfer, frame.content_peak(1000.0));
            frame.set_lut(lut);
        }
        change
    }

    /// (stage 19) The decoder's frame showing now, taken or not, with the generation it came at (none: none showing,
    /// or a frame in memory): what a surface made anew starts with — the page's again after picture-in-picture, a
    /// paused video's, which no new frame would bring.
    pub fn current_video(&self) -> Option<(u64, Arc<GpuVideoFrame>)> {
        let mut s = self.0.lock();
        let frame = s.last_video.clone()?;
        let lut = VideoOutput::lut_for(&mut s, frame.color.transfer, frame.content_peak(1000.0));
        frame.set_lut(lut);
        Some((s.generation, frame))
    }
}

/// What decodes the frame of a media at a time, apart from any player (Nucleus's thumbnails): `(uri, position_ms,
/// seek_mode, headers)` to the frame containing the position ([`SeekMode::EXACT`]) or the key frame nearest it
/// ([`SeekMode::CLOSEST_SYNC`]: that frame alone decoded, none before it), as displayed (its pixels' aspect ratio
/// said, turned as the container says); none when the media can't be read or has no video. Run off the UI thread
/// (it blocks while it decodes), on any thread: every platform's decodes on whichever thread calls it (Android's
/// attaching it to the JVM), as Android's `MediaMetadataRetriever` does.
pub type FrameDecoder = Arc<dyn Fn(&str, i64, SeekMode, &BTreeMap<String, String>) -> Option<VideoFrame> + Send + Sync>;

/// What decodes the frame of a media at a time where the platform has no thread to block on it (the web: its own
/// `<video>`, sought, drawn into a canvas), on the UI thread: `(uri, position_ms, seek_mode, max_size, headers)` to
/// the frame a [`FrameDecoder`] gives, already scaled to fit `max_size` × `max_size` or not; none when the media
/// can't be read.
pub type FrameLoader = Rc<
    dyn Fn(&str, i64, SeekMode, i32, &BTreeMap<String, String>) -> Pin<Box<dyn Future<Output = Option<VideoFrame>>>>,
>;

/// What looks into a media without playing it ([`probe_media`](crate::probe_media)): `(uri, headers)` to what it is.
/// Run off the UI thread (it blocks while it reads), on any thread.
pub type MediaProber = Arc<dyn Fn(&str, &BTreeMap<String, String>) -> ProbeOutcome + Send + Sync>;

/// The same where the platform has no thread to block on it (the web: the page fetches the file's parts), on the UI
/// thread.
pub type MediaProbeLoader = Rc<dyn Fn(&str, &BTreeMap<String, String>) -> Pin<Box<dyn Future<Output = ProbeOutcome>>>>;

/// (stage 20) What runs a job on the one thread an engine's sessions must be opened, called and released on, where
/// they can't be on any thread (ExoPlayer's: Java's main thread, its application looper): the job queued there.
pub type SessionThread = Arc<dyn Fn(Box<dyn FnOnce() + Send>) + Send + Sync>;

/// What fetches a side file of a media (an external subtitle track's) where the platform has no blocking HTTP
/// client to run off the UI thread (the web: the page's `fetch`), on the UI thread: a URL (or a file the app holds)
/// to a future of its body, none when it can't be read.
pub type Fetcher = Rc<dyn Fn(&str) -> Pin<Box<dyn Future<Output = Option<Vec<u8>>>>>>;

/// One opened source (Nucleus's `PlaybackSession`): the engine's calls, made by the state on the UI thread.
pub trait PlaybackSession {
    /// Starts or resumes playback; nothing is reported back, [`position_ms`](Self::position_ms) moves.
    fn play(&self);
    /// Pauses playback.
    fn pause(&self);
    /// Seeks to `position_ms` (clamped to the duration already) and shows the frame whose presentation interval
    /// contains it, not the next one; answered by [`SessionListener::on_seek_completed`].
    fn seek_to(&self, position_ms: i64);
    /// How the next seeks land. An engine without key-frame seeks keeps seeking exactly, and says so with
    /// [`seeks_to_key_frames`](Self::seeks_to_key_frames) false.
    fn set_seek_mode(&self, mode: SeekMode) {
        let _ = mode;
    }
    /// Whether [`SeekMode::CLOSEST_SYNC`] lands seeks on key frames.
    fn seeks_to_key_frames(&self) -> bool {
        false
    }
    /// Output gain, `0..1`, clamped already.
    fn set_volume(&self, volume: f32);
    /// (stage 21) The sound sent to `device` (none: the platform's default, followed as it changes); whether the
    /// engine plays there (an engine that can't choose: false, its sound on the default).
    fn set_preferred_audio_device(&self, device: Option<&kompoz_audio::AudioDeviceInfo>) -> bool {
        let _ = device;
        false
    }
    /// Playback rate, clamped to the supported range already.
    fn set_rate(&self, rate: f32);
    /// Whether a rate other than 1 keeps the pitch (time-stretched) or shifts it with the speed.
    fn set_preserves_pitch(&self, preserves: bool) {
        let _ = preserves;
    }
    /// Whether silent passages are skipped; an engine that can't ignores it ([`skips_silence`](Self::skips_silence)
    /// false).
    fn set_skip_silence(&self, skip: bool) {
        let _ = skip;
    }
    fn skips_silence(&self) -> bool {
        false
    }
    /// Audio processing after decoding: a gain of `loudness_gain_db` (0: none) and peaking filters for `bands`
    /// (empty: flat), clamped already.
    fn set_audio_effects(&self, loudness_gain_db: f32, bands: &[EqualizerBand]) {
        let _ = (loudness_gain_db, bands);
    }
    /// The RMS level of the audio output after the effects, in dBFS; none where the engine can't measure it.
    fn output_level_db(&self) -> Option<f32> {
        None
    }
    /// (stage 20) The player's tap ([`AudioTap`](crate::audio::AudioTap)), told once as the session is opened: the
    /// engine hands it the sound it plays after the effects, each block stamped with its time on
    /// [`heard_time_us`](Self::heard_time_us)'s clock (most engines: their effects' [`set_tap`]), only while it is
    /// observed. False where the engine can't (no spectrum: [`heard_audio`](Self::heard_audio) may still give it).
    ///
    /// [`set_tap`]: crate::audio::AudioEffects::set_tap
    fn set_audio_tap(&self, tap: Arc<crate::audio::AudioTap>) -> bool {
        let _ = tap;
        false
    }
    /// (stage 20) Where the sound heard now is on the clock the tap's blocks are stamped with, in µs: the media's
    /// position (what is heard, the output's latency accounted for), the default; an engine stamping its blocks
    /// otherwise says so here. None when nothing is heard.
    fn heard_time_us(&self) -> Option<i64> {
        Some(self.position_ms() * 1000)
    }
    /// (stage 20) The sound heard now, where the engine measures it itself instead of through the tap (the web's
    /// `<video>`: its graph's analyser): the last `out.len()` samples, mixed to mono, and their rate; none to read
    /// the tap (the default).
    fn heard_audio(&self, out: &mut [f32]) -> Option<u32> {
        let _ = out;
        None
    }
    /// (stage 17 V7) Shows the video in `surface`, a surface of the system's own (media3's `SurfaceView` way: the
    /// system composites it, the app leaving a hole for it), instead of handing frames to the output; none: frames
    /// to the output again. False where the engine can't (the frames keep going to the output).
    fn set_native_surface(&self, surface: Option<NativeVideoSurface>) -> bool {
        let _ = surface;
        false
    }
    /// Whether the engine loops by itself, gaplessly, when told to ([`set_looping`](Self::set_looping)): it then
    /// reports each wrap with [`SessionListener::on_looped`], never the end while looping. Otherwise the player
    /// loops by seeking back to 0 at the end.
    /// (stage 19) Whether the system shows the session's video alone in its own picture-in-picture window (macOS's
    /// AVKit, a browser's `<video>` picture-in-picture): what the video player's `enter_pip` asks first.
    fn picture_in_picture_supported(&self) -> bool {
        false
    }
    /// The system's picture-in-picture of the video asked open or closed; told back by
    /// [`SessionListener::on_picture_in_picture`] as it does (it may refuse: nothing told).
    fn set_picture_in_picture(&self, active: bool) {
        let _ = active;
    }
    fn loops_natively(&self) -> bool {
        false
    }
    /// Loops at the end of the media (only called when it [loops natively](Self::loops_natively)).
    fn set_looping(&self, looping: bool) {
        let _ = looping;
    }
    /// Whether the engine can go on into a next source inside this session, gaplessly
    /// ([`queue_next`](Self::queue_next)), reporting [`SessionListener::on_item_transition`] instead of the end.
    /// Otherwise the player prepares the next source in a session of its own and swaps it in at the end.
    fn queues_next(&self) -> bool {
        false
    }
    /// Plays `uri` after the current source, in this session (only called when it [queues](Self::queues_next)).
    fn queue_next(&self, uri: &str) {
        let _ = uri;
    }
    /// Forgets the source [`queue_next`](Self::queue_next) queued, if it hasn't started.
    fn clear_next(&self) {}
    /// (stage 21) The crossfade into the source [`queue_next`](Self::queue_next) queues (none: back to back): true
    /// where the engine overlaps the two itself, mixing their samples along its curve; false where it can't (the
    /// player then overlaps two sessions of its own, their volumes faded).
    fn set_crossfade(&self, crossfade: Option<crate::types::MediaCrossfade>) -> bool {
        crossfade.is_none()
    }
    /// Plays the track `id` of [`SessionListener::on_tracks`]: that audio language, that video variant (no longer
    /// adaptive), those subtitles (their cues reported through [`SessionListener::on_cues`]).
    fn select_track(&self, id: &str) {
        let _ = id;
    }
    /// Back to the engine's own choice: adaptive video, the default audio, no subtitles.
    fn clear_track_selection(&self, r#type: TrackType) {
        let _ = r#type;
    }
    /// The position in milliseconds. Cheap, read at any rate.
    fn position_ms(&self) -> i64;
    /// The positions a live stream can seek to (its DVR window), in the position's timeline; none when the media
    /// isn't live or keeps no window. Cheap.
    fn seekable_ms(&self) -> Option<RangeInclusive<i64>> {
        None
    }
    /// The start of the frame on screen, rounded up to the millisecond, or none when the engine can't tell: a
    /// paused player's position (the position and the picture then name the same frame).
    fn displayed_frame_ms(&self) -> Option<i64> {
        None
    }
    /// Frames shown and dropped, and media buffered ahead, since the session opened. Cheap.
    fn stats(&self) -> PlaybackStats {
        PlaybackStats::default()
    }
    /// Where its frames go, for the surface (none: an audio player's, or an engine drawing elsewhere). Read once
    /// the engine's `open` returned.
    fn video_output(&self) -> Option<VideoOutput> {
        None
    }
    /// Frees every engine resource. Idempotent; nothing is reported once it returns.
    fn release(&self);
}

/// Opens sessions; one per platform (Nucleus's `PlaybackEngine`).
pub trait PlaybackEngine {
    /// Starts opening `uri` (a URL, a file path, or a `file:` URI) and gives its session at once, `headers` sent
    /// with every HTTP request it makes for it. The outcome reaches `listener`: ready, or an error. Never panics: a
    /// source that can't even be tried is reported to the listener.
    fn open(&self, uri: &str, listener: SessionListener, headers: &BTreeMap<String, String>)
    -> Rc<dyn PlaybackSession>;
    /// The URI [`open_asset`](crate::MediaPlaybackState::open_asset) opens for a bundled `file_name`, or none where
    /// the platform has no bundled assets.
    fn asset_uri(&self, file_name: &str) -> Option<String> {
        let _ = file_name;
        None
    }
    /// Empties the platform's media cache, where it has one.
    fn clear_cache(&self) {}
    /// What decodes single frames for thumbnails, where the engine can, off the UI thread.
    fn frame_decoder(&self) -> Option<FrameDecoder> {
        None
    }
    /// The same where the engine decodes them asynchronously on the UI thread (the web's), preferred to
    /// [`frame_decoder`](Self::frame_decoder) when there is one.
    fn frame_loader(&self) -> Option<FrameLoader> {
        None
    }
    /// What looks into a media off the UI thread, where the platform reads more than files and http(s) URLs or knows
    /// more formats than KompozR's own reader (Android's; none: [`probe_uri`](crate::probe::probe_uri)). What it
    /// doesn't know is opened in a session.
    fn media_prober(&self) -> Option<MediaProber> {
        None
    }
    /// The same where the platform reads asynchronously on the UI thread (the web's), preferred to
    /// [`media_prober`](Self::media_prober) when there is one.
    fn media_probe_loader(&self) -> Option<MediaProbeLoader> {
        None
    }
    /// What fetches side files where the platform fetches asynchronously on the UI thread (the web's), preferred to
    /// the HTTP client ([`media_http_client`]) and the file system when there is one.
    fn fetcher(&self) -> Option<Fetcher> {
        None
    }
    /// Whether it plays anything at all (an [`UnavailableEngine`] doesn't).
    fn plays(&self) -> bool {
        true
    }
    /// (stage 20) The one thread its sessions live on, where that isn't whichever thread opens them (ExoPlayer's: Java's
    /// main thread); none (the default): any thread — GStreamer's, Media Foundation's, AVFoundation's, MediaCodec's
    /// and KompozR's own sessions run on threads of their own, whatever thread calls them. What opens a session off
    /// the UI thread ([`probe_media`](crate::probe_media) on a thread of the app's own) opens it there.
    fn session_thread(&self) -> Option<SessionThread> {
        None
    }
}

/// What an engine is made for (Nucleus's `createMediaPlaybackState`'s parameters).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct EngineConfig {
    /// How the audio mixes with other apps' (mobile).
    pub audio_mode: AudioMode,
    /// On-disk caching of streamed media (Android and iOS).
    pub cache_config: CacheConfig,
    /// The sound of any media without decoding its picture (an audio player).
    pub audio_only: bool,
    /// (stage 17 V8) Which engine plays on Android (ignored elsewhere).
    pub android_engine: crate::types::AndroidEngine,
    /// (stage 18) Whether KompozR's own video decoders play a picture: where the platform has none (the default),
    /// never, or first.
    pub extension_renderer_mode: crate::types::ExtensionRendererMode,
}

/// A thread's own engine maker ([`set_playback_engine_factory`]: a test's engine).
pub type PlaybackEngineFactory = Rc<dyn Fn(&EngineConfig) -> Rc<dyn PlaybackEngine>>;

/// (stage 20) The platform's engine maker ([`set_platform_playback_engine_factory`]): the process's, reached from
/// every thread, each making its engine on the thread that asks.
pub type PlatformEngineFactory = Arc<dyn Fn(&EngineConfig) -> Rc<dyn PlaybackEngine> + Send + Sync>;

kompoz_runtime::tls::thread_local! {
    static FACTORY: RefCell<Option<PlaybackEngineFactory>> = const { RefCell::new(None) };
}

static PLATFORM_FACTORY: RwLock<Option<PlatformEngineFactory>> = RwLock::new(None);

/// Sets this thread's own engine maker, before the platform's (a test's engine, on its thread: the media states made
/// there open through it, whatever the platform's); none: the platform's again.
pub fn set_playback_engine_factory(factory: Option<PlaybackEngineFactory>) {
    FACTORY.with(|f| *f.borrow_mut() = factory);
}

/// (stage 20) Sets the platform's engine maker, the process's (the platform as it starts, once, before its first
/// window): every thread's engine from then on, the UI thread's and any other's — what decodes a video's thumbnail
/// on a thread of the app's own, and probes a media off the UI thread, is the platform's engine, as what plays on the
/// UI thread is. None: no platform engine (see [`make_playback_engine`]).
pub fn set_platform_playback_engine_factory(factory: Option<PlatformEngineFactory>) {
    *PLATFORM_FACTORY.write().unwrap_or_else(|e| e.into_inner()) = factory;
}

/// Whether an engine maker reaches this thread: its own, or the platform's.
pub fn has_playback_engine_factory() -> bool {
    FACTORY.with(|f| f.borrow().is_some()) || PLATFORM_FACTORY.read().unwrap_or_else(|e| e.into_inner()).is_some()
}

/// Whether the platform has an engine that plays (its maker set, and its engine not one saying it has none: the
/// headless platform's, a platform whose engine is turned off): what an app shows its players' extras by.
pub fn has_playback_engine() -> bool {
    has_playback_engine_factory() && make_playback_engine(&EngineConfig::default()).plays()
}

/// An engine for `config`, made on the calling thread, from any thread: this thread's own maker's (a test's), else
/// the platform's ([`set_platform_playback_engine_factory`]: every thread's, the same engine on a worker as on the UI
/// thread).
///
/// Without either and with no platform started in the process: on a thread of a KompozR host or in a coroutine of
/// KompozR's (stage 19: a test rule's thread, a test's dispatcher), the engine on the clock
/// ([`ClockedEngine`](crate::clocked::ClockedEngine)): the media an app's headless tests open play — their length and
/// picture read from their headers, their position moving with the test's clock — rather than failing. Elsewhere an
/// engine that plays and decodes nothing ([`UnavailableEngine`]), saying why, logged once — a thread of the app's own
/// before the platform started ([`NO_PLATFORM_ENGINE`]), a started platform without the media library
/// ([`NO_MEDIA_LIBRARY`]): never an engine that only seems to play.
pub fn make_playback_engine(config: &EngineConfig) -> Rc<dyn PlaybackEngine> {
    let own = FACTORY.with(|f| f.borrow().clone());
    if let Some(make) = own {
        return make(config);
    }
    let platform = PLATFORM_FACTORY.read().unwrap_or_else(|e| e.into_inner()).clone();
    if let Some(make) = platform {
        return make(config);
    }
    let started = kompoz_platform_sys::library::started_platform().is_some();
    if !started && kompoz_coroutines::Dispatcher::try_main().is_some() {
        let engine = crate::clocked::ClockedEngine::new();
        engine.set_plain_frames(config.extension_renderer_mode == crate::types::ExtensionRendererMode::OFF);
        return engine;
    }
    let why = if started { NO_MEDIA_LIBRARY } else { NO_PLATFORM_ENGINE };
    static TOLD: AtomicBool = AtomicBool::new(false);
    if !TOLD.swap(true, Ordering::Relaxed) {
        kompoz_platform_sys::system::log(&format!("kompoz: media: {why}"));
    }
    Rc::new(UnavailableEngine::new(why))
}

/// Why a thread before the platform started has no engine.
pub const NO_PLATFORM_ENGINE: &str = "no media engine: the platform hasn't started (it sets its engine as it starts, \
     before its first window; what opens, decodes or probes a media on a thread of its own before then finds none)";

/// Why a started platform has no engine: the media library (which sets the platform's) isn't in the app.
pub const NO_MEDIA_LIBRARY: &str = "no media engine: the app doesn't have KompozR's media library (kompoz-media: the \
     `media` feature of `kompoz`), which sets the platform's engine as it starts";

/// An engine that plays nothing and says why (a platform whose engine isn't there yet): every open fails with an
/// [`UnknownError`](crate::VideoPlayerError::UnknownError) of its reason.
pub struct UnavailableEngine {
    reason: String,
}

impl UnavailableEngine {
    pub fn new(reason: impl Into<String>) -> UnavailableEngine {
        UnavailableEngine { reason: reason.into() }
    }
}

impl PlaybackEngine for UnavailableEngine {
    fn plays(&self) -> bool {
        false
    }
    fn open(&self, _: &str, listener: SessionListener, _: &BTreeMap<String, String>) -> Rc<dyn PlaybackSession> {
        listener.on_error(SessionErrorKind::Unknown, self.reason.clone());
        Rc::new(FailedSession)
    }
}

/// A session that never opened (Nucleus's `FailedSession`): its error is reported, every call does nothing.
pub struct FailedSession;

impl PlaybackSession for FailedSession {
    fn play(&self) {}
    fn pause(&self) {}
    fn seek_to(&self, _: i64) {}
    fn set_volume(&self, _: f32) {}
    fn set_rate(&self, _: f32) {}
    fn position_ms(&self) -> i64 {
        0
    }
    fn release(&self) {}
}

/// What fetches an http(s) URL's body (none if it failed): the platform's HTTP client.
pub type HttpGet = fn(&str) -> Option<Vec<u8>>;

static HTTP: RwLock<Option<HttpGet>> = RwLock::new(None);

/// Sets the HTTP client the media modules fetch side files with (a subtitle track's, a playlist's): the platform's,
/// as it starts.
pub fn set_media_http_client(get: Option<HttpGet>) {
    *HTTP.write().unwrap_or_else(|e| e.into_inner()) = get;
}

/// The HTTP client the platform set, if any.
pub fn media_http_client() -> Option<HttpGet> {
    *HTTP.read().unwrap_or_else(|e| e.into_inner())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The tracks and ready an engine reports together are queued together, the tracks first: what other threads
    /// report meanwhile comes before or after both, never between (the UI thread can't see ready without them).
    #[test]
    fn the_tracks_and_ready_are_queued_together_tracks_first() {
        let queue = Arc::new(SerialQueue::default());
        let listener = SessionListener::new(7, queue.clone());
        let others: Vec<_> = (0..4)
            .map(|_| {
                let l = listener.clone();
                std::thread::spawn(move || {
                    for _ in 0..500 {
                        l.on_buffering(true);
                    }
                })
            })
            .collect();
        let track = MediaTrack::new("a:0", crate::TrackType::AUDIO);
        for _ in 0..200 {
            listener.on_tracks_and_ready(vec![track.clone()], MediaInfo::new(1_000, 0, 0));
        }
        for t in others {
            t.join().unwrap();
        }
        let waker = std::task::Waker::noop();
        let mut events = Vec::new();
        while let Poll::Ready(Job::Event { listener: id, generation, event }) = queue.poll_next(waker) {
            assert_eq!((id, generation), (listener.id(), 7));
            events.push(event);
        }
        assert_eq!(events.len(), 4 * 500 + 2 * 200);
        let mut pairs = 0;
        for (i, e) in events.iter().enumerate() {
            match e {
                SessionEvent::Tracks(t) => {
                    assert_eq!(t, std::slice::from_ref(&track));
                    assert!(matches!(events.get(i + 1), Some(SessionEvent::Ready(_))), "ready right after its tracks");
                    pairs += 1;
                }
                SessionEvent::Ready(_) => assert!(matches!(events[i - 1], SessionEvent::Tracks(_))),
                _ => {}
            }
        }
        assert_eq!(pairs, 200);
    }

    /// (stage 18) The part of a picture a cut surface shows, as cut from the stored pixels.
    #[test]
    fn a_pictures_part_is_cut_from_its_stored_pixels() {
        // (the whole: nothing cut, whatever is stored)
        assert_eq!(PicturePart::whole(400, 200).cut_of(1920, 1080), (0, 0, 0, 0));
        assert!(PicturePart::default().is_whole());
        // Crop of a 16:9 picture in a square box: 400 × 225 laid out, its middle 225 shown — the sides cut, scaled
        // to the stored 1920 × 1080.
        let crop = PicturePart { width: 400, height: 225, left: 87, top: 0, right: 312, bottom: 225 };
        assert!(!crop.is_whole());
        assert_eq!(crop.cut_of(1920, 1080), (418, 0, 422, 0));
        // An anamorphic picture's stored pixels are narrower than shown: scaled as stored.
        assert_eq!(crop.cut_of(1440, 1080), (313, 0, 317, 0));
        // Scrolled past the top: the top half cut.
        let scrolled = PicturePart { width: 320, height: 180, left: 0, top: 90, right: 320, bottom: 180 };
        assert_eq!(scrolled.cut_of(640, 360), (0, 180, 0, 0));
        // A sliver: a pixel left at least.
        let sliver = PicturePart { width: 1000, height: 100, left: 0, top: 0, right: 1, bottom: 100 };
        assert_eq!(sliver.cut_of(100, 10), (0, 0, 99, 0));
    }

    /// (stage 18) The part of a turned picture cut before it is turned (a sink turning it): the stored picture's
    /// margins. (The pixel checks: GStreamer's videoflip turning a 4 × 2 picture as each tag says.)
    #[test]
    fn a_turned_pictures_part_is_cut_from_its_stored_pixels() {
        // A phone's portrait clip, stored 1920 × 1080 and turned a quarter clockwise: shown 1080 × 1920. Crop in a
        // wide box shows its middle, cut above and below — the stored picture's left and right (its left is the
        // shown top).
        let middle = PicturePart { width: 200, height: 356, left: 0, top: 128, right: 200, bottom: 228 };
        assert_eq!(middle.cut_of(1080, 1920), (0, 690, 0, 690));
        assert_eq!(middle.cut_of_turned(1920, 1080, 1, false), (690, 0, 690, 0));
        // Not turned: as cut_of.
        assert_eq!(middle.cut_of_turned(1080, 1920, 0, false), middle.cut_of(1080, 1920));
        assert_eq!(middle.cut_of_turned(1080, 1920, 4, false), middle.cut_of(1080, 1920));
        // A 4 × 2 picture (pixels 0 1 2 3 / 4 5 6 7); its shown top-left quarter kept, each way it is turned.
        let corner = |w: i32, h: i32| PicturePart { width: w, height: h, left: 0, top: 0, right: w / 2, bottom: h / 2 };
        // rotate-90: shown 2 × 4 (4 0 / 5 1 / 6 2 / 7 3); its top-left 1 × 2 (4, 5) is the stored bottom-left pair.
        assert_eq!(corner(2, 4).cut_of_turned(4, 2, 1, false), (0, 1, 2, 0));
        // rotate-180: shown 7 6 5 4 / 3 2 1 0; its top-left 2 × 1 (7 6) is the stored bottom-right pair.
        assert_eq!(corner(4, 2).cut_of_turned(4, 2, 2, false), (2, 1, 0, 0));
        // rotate-270: shown 3 7 / 2 6 / 1 5 / 0 4; its top-left 1 × 2 (3, 2) is the stored top-right pair.
        assert_eq!(corner(2, 4).cut_of_turned(4, 2, 3, false), (2, 0, 0, 1));
        // flip-rotate-0: shown 3 2 1 0 / 7 6 5 4; its top-left 2 × 1 (3 2) is the stored top-right pair.
        assert_eq!(corner(4, 2).cut_of_turned(4, 2, 0, true), (2, 0, 0, 1));
        // flip-rotate-90: shown 7 3 / 6 2 / 5 1 / 4 0; its top-left 1 × 2 (7, 6) is the stored bottom-right pair.
        assert_eq!(corner(2, 4).cut_of_turned(4, 2, 1, true), (2, 1, 0, 0));
        // flip-rotate-270: shown 0 4 / 1 5 / 2 6 / 3 7; its top-left 1 × 2 (0, 1) is the stored top-left pair.
        assert_eq!(corner(2, 4).cut_of_turned(4, 2, 3, true), (0, 0, 2, 1));
    }

    /// (stage 18) A sink takes the decoder's frames instead of the output (the frame showing then at once); the
    /// output takes them again once it goes, the last one handed back.
    #[test]
    fn a_sink_takes_the_frames_while_it_is_set() {
        use kompoz_video::{PlaneLayout, VideoPixelFormat};
        let frame = |v: u8| {
            Arc::new(GpuVideoFrame::from_planes(
                2,
                2,
                VideoPixelFormat::Gray8,
                kompoz_video::VideoColor::BT709,
                vec![v; 4],
                vec![PlaneLayout { offset: 0, stride: 2 }],
            ))
        };
        let output = VideoOutput::new();
        let first = frame(1);
        output.publish_video(first.clone());
        assert!(matches!(output.take_change(), Some(OutputChange::Video(_))));
        let got = Arc::new(Mutex::new(Vec::new()));
        let sink: VideoSink = {
            let got = got.clone();
            Arc::new(move |f: &Arc<GpuVideoFrame>| got.lock().push(f.clone()))
        };
        output.set_sink(Some(sink));
        assert!(output.has_sink());
        output.publish_video(frame(2));
        assert!(output.take_change().is_none(), "nothing to the output");
        let seen: Vec<_> = got.lock().iter().map(|f| f.width).collect();
        assert_eq!(seen.len(), 2, "the frame showing, then the new one");
        assert!(Arc::ptr_eq(&got.lock()[0], &first));
        // (a colour transform reaches the layer too: the frame shown again with its LUT)
        use kompoz_video::{ColorTransform, Lut3d, LutStage};
        let invert = Arc::new(Lut3d::from_fn(2, |c| [1.0 - c[0], 1.0 - c[1], 1.0 - c[2]]));
        output.set_color_transform(ColorTransform::Lut { lut: invert, stage: LutStage::Display });
        {
            let got = got.lock();
            assert_eq!(got.len(), 3, "shown again through the transform");
            assert!(got[2].lut().is_some() && Arc::ptr_eq(&got[2], &got[1]));
        }
        assert!(output.take_change().is_none());
        output.set_sink(None);
        match output.take_change() {
            Some(OutputChange::Video(f)) => assert!(Arc::ptr_eq(&f, &got.lock()[1])),
            _ => panic!("the last frame back to the output"),
        }
    }

    /// (stage 19) The decoder's frame showing now stays there after it was taken and its surface let it go: a
    /// surface made anew while the video is paused (the page's after picture-in-picture) starts with it.
    #[test]
    fn the_frame_showing_now_is_kept_for_a_new_surface() {
        use kompoz_video::{PlaneLayout, VideoPixelFormat};
        let frame = |v: u8| {
            Arc::new(GpuVideoFrame::from_planes(
                2,
                2,
                VideoPixelFormat::Gray8,
                kompoz_video::VideoColor::BT709,
                vec![v; 4],
                vec![PlaneLayout { offset: 0, stride: 2 }],
            ))
        };
        let output = VideoOutput::new();
        assert!(output.current_video().is_none());
        output.publish_video(frame(1));
        output.publish_video(frame(2));
        // (taken by a surface, which then goes: nothing else holds it)
        let Some(OutputChange::Video(taken)) = output.take_change() else { panic!("the frame") };
        let weak = Arc::downgrade(&taken);
        drop(taken);
        let (generation, kept) = output.current_video().expect("the frame showing now");
        assert_eq!(generation, output.generation());
        assert!(Arc::ptr_eq(&kept, &weak.upgrade().expect("kept")));
        drop(kept);
        // A frame in memory, or the picture gone: none kept (its buffer back to the decoder).
        output.publish(VideoFrame::new(1, 1, vec![0; 4]));
        assert!(output.current_video().is_none() && weak.upgrade().is_none());
        output.publish_video(frame(3));
        output.clear();
        assert!(output.current_video().is_none());
    }

    fn track(r#type: TrackType, playable: bool, mime: &str) -> MediaTrack {
        MediaTrack { playable, sample_mime_type: Some(mime.into()), ..MediaTrack::new("", r#type) }
    }

    #[test]
    fn sound_no_decoder_plays_fails_a_media_without_a_picture() {
        let dts = track(TrackType::AUDIO, false, "audio/vnd.dts");
        let dts_hd = track(TrackType::AUDIO, false, "audio/vnd.dts.hd");
        let aac = track(TrackType::AUDIO, true, "audio/mp4a-latm");
        let avc = track(TrackType::VIDEO, true, "video/avc");
        let hevc_unplayable = track(TrackType::VIDEO, false, "video/hevc");
        // Sound alone: the error names the formats, each once.
        let why = unplayable_sound(&[dts.clone(), dts_hd.clone(), dts.clone()], true).expect("an error");
        assert_eq!(
            why,
            "format not supported: this device has no decoder for the media's sound (audio/vnd.dts, audio/vnd.dts.hd)"
        );
        // A picture plays, its sound listed as not playable.
        assert_eq!(unplayable_sound(&[avc.clone(), dts.clone()], true), None);
        // Opened for its sound only, or with a picture no decoder shows: the sound is all there is.
        assert!(unplayable_sound(&[avc.clone(), dts.clone()], false).is_some());
        assert!(unplayable_sound(&[hevc_unplayable, dts.clone()], true).is_some());
        // Another sound track plays; no sound at all is no sound's error.
        assert_eq!(unplayable_sound(&[dts.clone(), aac], false), None);
        assert_eq!(unplayable_sound(&[avc], false), None);
        let unknown = MediaTrack { playable: false, ..MediaTrack::new("a:0", TrackType::AUDIO) };
        assert!(unplayable_sound(&[unknown], true).is_some_and(|w| w.ends_with("(an unknown format)")));
    }
}
