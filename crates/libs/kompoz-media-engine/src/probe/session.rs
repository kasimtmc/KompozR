//! What the platform's engine says of a media KompozR's own reader doesn't know: opened in a session that is never
//! played, silent, its description, its tracks and its first frame's colours taken, then released.
//!
//! (stage 20) From any thread: the session is opened on the calling thread (every engine's sessions run on threads of
//! their own), or on its engine's one thread where it has one ([`PlaybackEngine::session_thread`]: ExoPlayer's, Java's
//! main thread), parked there and released there; what it reports is read here. Its time limits are the coroutine's
//! dispatcher's (a test's virtual clock), the wall clock's on a thread of the app's own with its own executor.

use super::{DynamicRange, MediaProbe, ProbedAudioTrack, ProbedSubtitleTrack, ProbedVideo};
use crate::engine::{
    EngineConfig, GpuVideoFrame, Job, MediaInfo, OutputChange, PlaybackEngine, PlaybackSession, SerialQueue,
    SessionEvent, SessionListener, SessionThread, VideoOutput,
};
use crate::types::{MediaTrack, TrackType};
use kompoz_coroutines::sync::Mutex;
use kompoz_coroutines::with_timeout_or_null;
use kompoz_video::{ColorTransfer, VideoColor};
use std::cell::RefCell;
use std::collections::{BTreeMap, HashMap};
use std::future::Future;
use std::rc::Rc;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::task::{Poll, Waker};
use std::time::Duration;

/// How long a session has to open.
const OPENING: Duration = Duration::from_secs(15);
/// How long its tracks and its first frame have to come once it is open.
const SETTLING: Duration = Duration::from_secs(2);

kompoz_runtime::tls::thread_local! {
    /// One session at a time on a thread: a list probing hundreds of files doesn't open hundreds of decoders.
    static ONE: Mutex = Mutex::new(false);
    /// The sessions opened on this thread (an engine's session thread) for probes on other threads, by id.
    static PARKED: RefCell<HashMap<u64, Rc<dyn PlaybackSession>>> = RefCell::new(HashMap::new());
}

static NEXT_PARKED: AtomicU64 = AtomicU64::new(1);

/// The lock, given back however the probe ends.
struct Turn(Mutex);

impl Drop for Turn {
    fn drop(&mut self) {
        self.0.unlock(None);
    }
}

/// Where an open session is: here, or parked on its engine's thread.
enum Held {
    Here(Rc<dyn PlaybackSession>),
    There(SessionThread, u64),
}

/// An open session, released however the probe ends (its coroutine cancelled too).
struct Opened {
    held: Held,
    queue: Arc<SerialQueue>,
}

impl Drop for Opened {
    fn drop(&mut self) {
        match &self.held {
            Held::Here(session) => session.release(),
            // (queued after its opening: released there once opened)
            Held::There(thread, id) => {
                let id = *id;
                thread(Box::new(move || {
                    if let Some(session) = PARKED.with(|p| p.borrow_mut().remove(&id)) {
                        session.release();
                    }
                }));
            }
        }
        self.queue.close();
    }
}

/// What a session has said so far.
#[derive(Default)]
struct Said {
    info: Option<MediaInfo>,
    tracks: Option<Vec<MediaTrack>>,
    frame: Option<Arc<GpuVideoFrame>>,
    /// A frame came, of whatever kind.
    framed: bool,
    failed: bool,
}

impl Said {
    /// Everything that can be waited for.
    fn complete(&self) -> bool {
        self.tracks.is_some() && (self.framed || self.info.as_ref().is_some_and(|i| !i.has_video))
    }
}

/// Opens `uri` with `engine` (made for `config`): what it is, none when it can't be opened in time.
pub async fn probe(
    engine: Rc<dyn PlaybackEngine>,
    config: EngineConfig,
    uri: String,
    headers: BTreeMap<String, String>,
) -> Option<MediaProbe> {
    let one = ONE.with(Mutex::clone);
    one.lock(None).await;
    let _turn = Turn(one);
    let queue = Arc::new(SerialQueue::default());
    let listener = SessionListener::new(0, queue.clone());
    let (opened, output) = match engine.session_thread() {
        None => {
            let session = engine.open(&uri, listener, &headers);
            session.set_volume(0.0);
            let output = session.video_output();
            (Rc::new(Opened { held: Held::Here(session), queue }), output)
        }
        Some(thread) => {
            let id = NEXT_PARKED.fetch_add(1, Ordering::Relaxed);
            let reply = Arc::new(Reply::default());
            let r = reply.clone();
            thread(Box::new(move || {
                let session = crate::engine::make_playback_engine(&config).open(&uri, listener, &headers);
                session.set_volume(0.0);
                let output = session.video_output();
                PARKED.with(|p| p.borrow_mut().insert(id, session));
                r.give(output);
            }));
            // (released there however this ends, even before it was opened)
            let opened = Rc::new(Opened { held: Held::There(thread, id), queue });
            let output = within(OPENING, reply.taken()).await?;
            (opened, output)
        }
    };
    let said = Rc::new(RefCell::new(Said::default()));
    let wait = |limit: Duration, done: fn(&Said) -> bool| {
        let (opened, said, output) = (opened.clone(), said.clone(), output.clone());
        within(limit, async move { listen(&opened.queue, output.as_ref(), &said, done).await })
    };
    wait(OPENING, |s| s.info.is_some()).await?;
    if said.borrow().failed {
        return None;
    }
    // (what doesn't come in time is told without)
    wait(SETTLING, Said::complete).await;
    let said = said.take();
    described(&said.info?, said.tracks.unwrap_or_default(), said.frame.as_deref())
}

/// A session's output, handed back from its engine's thread.
#[derive(Default)]
struct Reply {
    slot: parking_lot::Mutex<(Option<Option<VideoOutput>>, Option<Waker>)>,
}

impl Reply {
    fn give(&self, output: Option<VideoOutput>) {
        let waker = {
            let mut s = self.slot.lock();
            s.0 = Some(output);
            s.1.take()
        };
        if let Some(w) = waker {
            w.wake();
        }
    }

    async fn taken(self: Arc<Self>) -> Option<VideoOutput> {
        std::future::poll_fn(|cx| {
            let mut s = self.slot.lock();
            match s.0.take() {
                Some(output) => Poll::Ready(output),
                None => {
                    s.1 = Some(cx.waker().clone());
                    Poll::Pending
                }
            }
        })
        .await
    }
}

/// `work`, given up after `limit`: by the coroutine's dispatcher (its clock: a test's virtual one), or — polled by an
/// executor of the app's own on a thread of its own, outside KompozR's coroutines — by the wall clock.
async fn within<T: 'static>(limit: Duration, work: impl Future<Output = T> + 'static) -> Option<T> {
    #[cfg(not(target_family = "wasm"))]
    if kompoz_coroutines::Dispatcher::try_current().is_none() {
        let deadline = Deadline::after(limit);
        let mut work = std::pin::pin!(work);
        return std::future::poll_fn(|cx| {
            if let Poll::Ready(value) = work.as_mut().poll(cx) {
                return Poll::Ready(Some(value));
            }
            if deadline.passed(cx.waker()) { Poll::Ready(None) } else { Poll::Pending }
        })
        .await;
    }
    with_timeout_or_null(limit, move |_| work).await
}

/// A time limit on the wall clock: a thread of its own waits for it, gone as soon as the limit is dropped.
#[cfg(not(target_family = "wasm"))]
struct Deadline {
    state: Arc<parking_lot::Mutex<(bool, Option<Waker>)>>,
    _stop: std::sync::mpsc::Sender<()>,
}

#[cfg(not(target_family = "wasm"))]
impl Deadline {
    fn after(limit: Duration) -> Deadline {
        let state = Arc::new(parking_lot::Mutex::new((false, None::<Waker>)));
        let (stop, stopped) = std::sync::mpsc::channel::<()>();
        let s = state.clone();
        let waited = std::thread::Builder::new().name("kompoz-probe-deadline".into()).spawn(move || {
            if stopped.recv_timeout(limit) == Err(std::sync::mpsc::RecvTimeoutError::Timeout) {
                let waker = {
                    let mut s = s.lock();
                    s.0 = true;
                    s.1.take()
                };
                if let Some(w) = waker {
                    w.wake();
                }
            }
        });
        // (no thread to wait with: no time at all)
        if waited.is_err() {
            state.lock().0 = true;
        }
        Deadline { state, _stop: stop }
    }

    /// Whether the time ran out; if not, `waker` is woken when it does.
    fn passed(&self, waker: &Waker) -> bool {
        let mut s = self.state.lock();
        if !s.0 {
            s.1 = Some(waker.clone());
        }
        s.0
    }
}

/// Takes what the session reports and its frames into `said`, until it is `done` or failed.
async fn listen(queue: &SerialQueue, output: Option<&VideoOutput>, said: &RefCell<Said>, done: fn(&Said) -> bool) {
    std::future::poll_fn(|cx| {
        let mut s = said.borrow_mut();
        while let Poll::Ready(job) = queue.poll_next(cx.waker()) {
            let Job::Event { event, .. } = job else { continue };
            match event {
                SessionEvent::Ready(info) => s.info = Some(info),
                SessionEvent::Tracks(tracks) => s.tracks = Some(tracks),
                SessionEvent::VideoSize(w, h) => {
                    if let Some(info) = s.info.as_mut() {
                        (info.width, info.height, info.has_video) = (w, h, w > 0 && h > 0);
                    }
                }
                SessionEvent::Error(..) => s.failed = true,
                _ => {}
            }
        }
        if let Some(output) = output {
            let seen = output.generation();
            match output.take_change() {
                Some(OutputChange::Video(frame)) => (s.framed, s.frame) = (true, Some(frame)),
                Some(OutputChange::Frame(_)) => s.framed = true,
                _ => {}
            }
            // (woken at the next one; one that came meanwhile is looked at now)
            if output.poll_change(seen, cx.waker()).is_ready() {
                cx.waker().wake_by_ref();
            }
        }
        if s.failed || done(&s) { Poll::Ready(()) } else { Poll::Pending }
    })
    .await;
}

fn described(info: &MediaInfo, tracks: Vec<MediaTrack>, frame: Option<&GpuVideoFrame>) -> Option<MediaProbe> {
    let of = |kind: TrackType| tracks.iter().filter(move |t| t.r#type == kind);
    let video = info.has_video.then(|| {
        let color = frame.map_or(VideoColor::from_h273(2, 2, 2, false, info.height), |f| f.color);
        ProbedVideo {
            width: info.width,
            height: info.height,
            rotation: frame.map_or(0, |f| f.quarter_turns.rem_euclid(4) * 90),
            frame_rate: info.frame_rate,
            // (the engine's codec of the picture on screen, else of any)
            mime_type: of(TrackType::VIDEO)
                .find(|t| t.selected && t.sample_mime_type.is_some())
                .or_else(|| of(TrackType::VIDEO).find(|t| t.sample_mime_type.is_some()))
                .and_then(|t| t.sample_mime_type.clone()),
            bitrate: of(TrackType::VIDEO).find(|t| t.selected && t.bitrate > 0).map(|t| t.bitrate.into()),
            // (an RGB frame was converted: its depth isn't the video's)
            bit_depth: frame.filter(|f| f.format.is_ycbcr()).map(|f| f.format.code_scale().0 as i32),
            dynamic_range: match DynamicRange::of(&color) {
                DynamicRange::Hdr10 if frame.is_some_and(|f| f.dynamic_hdr.is_some()) => DynamicRange::Hdr10Plus,
                range => range,
            },
            log_curve: match color.transfer {
                ColorTransfer::Log(curve) => Some(curve),
                _ => None,
            },
            color,
            ..ProbedVideo::default()
        }
    });
    // (the engine describes the track that would play)
    let shape = |plays: bool| if plays { (info.audio_channels, info.audio_sample_rate) } else { (None, None) };
    let only = of(TrackType::AUDIO).count() == 1;
    let mut audio_tracks: Vec<ProbedAudioTrack> = of(TrackType::AUDIO)
        .map(|t| {
            let (channels, sample_rate) = shape(t.selected || only);
            ProbedAudioTrack {
                mime_type: t.sample_mime_type.clone(),
                channels,
                sample_rate,
                language: t.language.clone(),
                label: t.label.clone(),
                is_default: t.selected,
            }
        })
        .collect();
    if audio_tracks.is_empty() && info.has_audio {
        let (channels, sample_rate) = shape(true);
        audio_tracks.push(ProbedAudioTrack { channels, sample_rate, is_default: true, ..ProbedAudioTrack::default() });
    }
    let subtitle_tracks: Vec<ProbedSubtitleTrack> = of(TrackType::TEXT)
        .map(|t| ProbedSubtitleTrack {
            mime_type: t.sample_mime_type.clone(),
            language: t.language.clone(),
            label: t.label.clone(),
            is_default: t.selected,
        })
        .collect();
    (video.is_some() || !audio_tracks.is_empty() || !subtitle_tracks.is_empty()).then(|| MediaProbe {
        duration_ms: Some(info.duration_ms).filter(|ms| *ms > 0),
        mime_type: info.mime_type.clone(),
        video,
        audio_tracks,
        subtitle_tracks,
    })
}
