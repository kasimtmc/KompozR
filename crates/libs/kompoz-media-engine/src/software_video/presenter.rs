//! The decoding and showing of a video stream by KompozR's decoders, against a session's clock: a thread of its own
//! (on the web, where a module has no threads, the platform's loop pumps it), a few frames decoded ahead of the
//! clock, each shown when the clock reaches its time.
//!
//! - **Seeks**: the source goes to the key frame before the target, the decoder forgets the stream, and the frames
//!   before the target are decoded and not shown (an exact seek; one to the key frame shows the key frame). The
//!   first frame after a seek (and after the start) is shown at once, whatever the clock says: a paused player shows
//!   where it was sought.
//! - **Late frames**: when the clock has passed a frame and the next is due too, the frame isn't shown (dropped).
//!   When decoding falls more than half a second behind the clock, the frames up to the next key frame are passed
//!   over undecoded and decoding starts again from it (what Media3's decoder renderers do).
//! - **Memory**: at most [`AHEAD`] frames wait, each the decoder's pooled planes; a frame dropped or replaced on the
//!   output goes back to the pool as soon as the renderer lets it go.
//! - **Waited for**: (stage 20) the first frame after the start or a seek is background work until it is shown (or
//!   the stream ends first, or the presenter is released): a test's idle and a headless script's next frame wait for
//!   it ([`kompoz_coroutines::BackgroundWork`]), so a run shows it at the same frame on any machine. Natively only:
//!   on the web the platform's loop pumps it between frames.

use super::CodedFrame;
use super::decoder::{DecodedFrame, SoftwareVideoDecoder};
use crate::engine::VideoOutput;
use std::collections::VecDeque;
use std::sync::atomic::{AtomicBool, AtomicI64, AtomicU64, Ordering};
use std::sync::{Arc, Condvar, Mutex};
use std::time::Duration;

/// How many decoded frames wait to be shown.
pub const AHEAD: usize = 4;
/// How far behind the clock decoding may fall before frames are passed over to the next key frame.
const LATE_US: i64 = 500_000;
/// How long the thread waits at most before it looks at the clock again (clocks that don't wake it: a platform
/// player's position read).
const POLL: Duration = Duration::from_millis(8);

/// What a source of coded frames has next.
#[derive(Debug, PartialEq, Eq)]
pub enum SourceNext {
    Frame(CodedFrame),
    /// Nothing yet (a stream still loading): asked again a little later.
    Pending,
    End,
}

/// Where coded frames come from: KompozR's demuxer ([`demux::VideoDemuxer`](super::demux::VideoDemuxer)), or a
/// platform's sample reader (Android's MediaExtractor, macOS's AVAssetReader, Media Foundation's source reader).
pub trait CodedSource: Send {
    fn next(&mut self) -> SourceNext;
    /// Goes to the key frame at or before `us` (the first frame if none): the next frame is it. Its time, when
    /// known.
    fn seek(&mut self, us: i64) -> Option<i64>;
    /// (sound) How much of the end of the frame just given is padding to drop, in µs (Matroska's DiscardPadding).
    fn discard_us(&self) -> i64 {
        0
    }
}

/// The time a session's picture follows: its sound's, where the platform plays the sound; a [`WallClock`] where it
/// plays none.
pub trait PresentationClock: Send + Sync {
    /// The media's time now, in µs; none while it doesn't run yet (before the first sound is heard).
    fn now_us(&self) -> Option<i64>;
    /// How fast it moves (0: paused).
    fn rate(&self) -> f64;
}

/// A clock of its own: the time the session sets, running at its rate while it plays.
#[derive(Debug, Default)]
pub struct WallClock {
    inner: Mutex<WallState>,
}

#[derive(Debug, Default)]
struct WallState {
    base_us: i64,
    since: Option<kompoz_runtime::clock::Instant>,
    rate: f64,
    playing: bool,
    end_us: Option<i64>,
}

impl WallClock {
    pub fn new() -> WallClock {
        WallClock { inner: Mutex::new(WallState { rate: 1.0, ..WallState::default() }) }
    }

    fn now(s: &WallState) -> i64 {
        let run = s.since.map_or(0, |t| (t.elapsed().as_secs_f64() * 1e6 * s.rate) as i64);
        let now = s.base_us.saturating_add(run);
        s.end_us.map_or(now, |end| now.min(end))
    }

    /// The time now, in µs.
    pub fn position_us(&self) -> i64 {
        WallClock::now(&self.inner.lock().unwrap_or_else(|e| e.into_inner()))
    }

    fn update(&self, f: impl FnOnce(&mut WallState)) {
        let mut s = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        s.base_us = WallClock::now(&s);
        s.since = s.since.map(|_| kompoz_runtime::clock::Instant::now());
        f(&mut s);
        s.since = (s.playing && s.rate > 0.0).then(kompoz_runtime::clock::Instant::now);
    }

    pub fn set_playing(&self, playing: bool) {
        self.update(|s| s.playing = playing);
    }

    pub fn is_playing(&self) -> bool {
        self.inner.lock().unwrap_or_else(|e| e.into_inner()).playing
    }

    pub fn set_rate(&self, rate: f64) {
        self.update(|s| s.rate = rate.max(0.0));
    }

    pub fn set_position_us(&self, us: i64) {
        self.update(|s| s.base_us = us);
    }

    /// Where it stops (the media's end); none: it runs on.
    pub fn set_end_us(&self, end: Option<i64>) {
        self.update(|s| s.end_us = end);
    }
}

impl PresentationClock for WallClock {
    fn now_us(&self) -> Option<i64> {
        Some(self.position_us())
    }

    fn rate(&self) -> f64 {
        let s = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        if s.playing { s.rate } else { 0.0 }
    }
}

/// What the decoding thread tells its session.
#[derive(Clone, Debug, PartialEq)]
pub enum PresenterEvent {
    /// The pictures' size as shown changed (the first frame's, a stream's size change).
    Size(i32, i32),
    /// The first frame after a seek (or the start) is shown: its time. `seek` is the seek's number
    /// ([`SoftwareVideo::seek`]'s), 0 for the start.
    Shown { pts_us: i64, seek: u64 },
    /// Every frame of the stream has been shown.
    Ended,
    /// The decoder refused the stream (the frames after it are passed over to the next key frame).
    Error(String),
}

/// What [`SoftwareVideo::stats`] counts.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct SoftwareVideoStats {
    pub decoded: u64,
    pub shown: u64,
    /// Frames decoded and not shown because they were late, and coded frames passed over undecoded.
    pub dropped: u64,
}

struct Pipeline {
    source: Box<dyn CodedSource>,
    decoder: SoftwareVideoDecoder,
    output: VideoOutput,
    clock: Arc<dyn PresentationClock>,
    events: Box<dyn Fn(PresenterEvent) + Send>,
    queue: VecDeque<DecodedFrame>,
    out: Vec<DecodedFrame>,
    /// The stream is read to its end (and the decoder drained).
    ended: bool,
    ended_told: bool,
    /// After a seek: frames before this aren't shown (the last of them kept in case none comes after), and the
    /// first one is shown at once; the seek's number.
    seeking: Option<(i64, u64)>,
    /// While a seek's (or the start's) first frame isn't shown: background work (see the module docs).
    first_frame: Option<kompoz_coroutines::BackgroundWork>,
    before_target: Option<DecodedFrame>,
    /// Coded frames are passed over until a key frame (after a seek, an error, or when far behind).
    to_key: bool,
    size: Option<(i32, i32)>,
}

struct Control {
    seek: Option<(i64, bool, u64)>,
    /// The seek's first frame as background work, from the seek asked for (on the caller's thread: waited for at
    /// once) until the pipeline takes it with the seek.
    seek_work: Option<kompoz_coroutines::BackgroundWork>,
    stop: bool,
    seeks: u64,
}

struct Shared {
    control: Mutex<Control>,
    wake: Condvar,
    pipeline: Mutex<Option<Pipeline>>,
    displayed_us: AtomicI64,
    has_displayed: AtomicBool,
    decoded: AtomicU64,
    shown: AtomicU64,
    dropped: AtomicU64,
}

/// A video stream decoded by KompozR's decoders and shown against a clock (module docs).
pub struct SoftwareVideo {
    shared: Arc<Shared>,
    thread: Mutex<Option<std::thread::JoinHandle<()>>>,
}

impl std::fmt::Debug for SoftwareVideo {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "SoftwareVideo({:?})", self.stats())
    }
}

/// What a step of the pipeline asks for next.
enum Next {
    /// More to do at once.
    Work,
    /// Nothing until this long has passed (or something wakes it).
    Wait(Duration),
}

impl SoftwareVideo {
    /// Decodes `source` with `decoder` and shows its frames on `output` as `clock` reaches them, telling `events`
    /// (called on the decoding thread). On native platforms a thread of its own does it; on the web the platform
    /// calls [`pump`](Self::pump).
    pub fn start(
        source: Box<dyn CodedSource>,
        decoder: SoftwareVideoDecoder,
        output: VideoOutput,
        clock: Arc<dyn PresentationClock>,
        events: Box<dyn Fn(PresenterEvent) + Send>,
    ) -> SoftwareVideo {
        let pipeline = Pipeline {
            source,
            decoder,
            output,
            clock,
            events,
            queue: VecDeque::new(),
            out: Vec::new(),
            ended: false,
            ended_told: false,
            seeking: Some((i64::MIN, 0)),
            first_frame: first_frame_work(),
            before_target: None,
            to_key: true,
            size: None,
        };
        let shared = Arc::new(Shared {
            control: Mutex::new(Control { seek: None, seek_work: None, stop: false, seeks: 0 }),
            wake: Condvar::new(),
            pipeline: Mutex::new(Some(pipeline)),
            displayed_us: AtomicI64::new(0),
            has_displayed: AtomicBool::new(false),
            decoded: AtomicU64::new(0),
            shown: AtomicU64::new(0),
            dropped: AtomicU64::new(0),
        });
        let thread = if cfg!(target_family = "wasm") {
            None
        } else {
            let s = Arc::clone(&shared);
            std::thread::Builder::new().name("kompoz-video-decode".into()).spawn(move || run(&s)).ok()
        };
        SoftwareVideo { shared, thread: Mutex::new(thread) }
    }

    /// Goes to `us`: exactly (the frame shown then), or to the key frame before it (`exact` false). Its number,
    /// which the [`PresenterEvent::Shown`] of its first frame carries.
    pub fn seek(&self, us: i64, exact: bool) -> u64 {
        let mut c = lock(&self.shared.control);
        c.seeks += 1;
        let n = c.seeks;
        c.seek = Some((us, exact, n));
        if c.seek_work.is_none() {
            c.seek_work = first_frame_work();
        }
        drop(c);
        self.shared.wake.notify_all();
        n
    }

    /// The clock changed (played, paused, its rate): the thread looks at it again at once.
    pub fn wake(&self) {
        let _c = lock(&self.shared.control);
        self.shared.wake.notify_all();
    }

    /// The time of the frame on the output, once one is.
    pub fn displayed_us(&self) -> Option<i64> {
        self.shared.has_displayed.load(Ordering::Acquire).then(|| self.shared.displayed_us.load(Ordering::Acquire))
    }

    /// Whether a first frame (the start's, a seek's) is waited for as background work.
    #[cfg(test)]
    pub(crate) fn waits_for_first_frame(&self) -> bool {
        // (the control's lock, then the pipeline's, as a step takes a seek's work from one to the other)
        let c = lock(&self.shared.control);
        c.seek_work.is_some() || lock(&self.shared.pipeline).as_ref().is_some_and(|p| p.first_frame.is_some())
    }

    pub fn stats(&self) -> SoftwareVideoStats {
        SoftwareVideoStats {
            decoded: self.shared.decoded.load(Ordering::Relaxed),
            shown: self.shared.shown.load(Ordering::Relaxed),
            dropped: self.shared.dropped.load(Ordering::Relaxed),
        }
    }

    /// Does the work due now on the caller's thread, for up to `budget` (where there is no thread of its own: the
    /// web). Nothing where a thread does it.
    pub fn pump(&self, budget: Duration) {
        if lock(&self.thread).is_some() {
            return;
        }
        let start = web_now();
        loop {
            match step(&self.shared) {
                Some(Next::Work) if web_now() - start < budget.as_secs_f64() * 1000.0 => continue,
                _ => return,
            }
        }
    }

    /// Stops decoding and lets the decoder, the source and the frames waiting go (the frame on the output stays
    /// until the output is cleared). Nothing is told after it returns.
    pub fn release(&self) {
        {
            let mut c = lock(&self.shared.control);
            c.stop = true;
            c.seek_work = None; // (no first frame to wait for any more; the pipeline's goes with it below)
        }
        self.shared.wake.notify_all();
        if let Some(t) = lock(&self.thread).take() {
            let _ = t.join();
        }
        lock(&self.shared.pipeline).take();
    }
}

impl Drop for SoftwareVideo {
    fn drop(&mut self) {
        self.release();
    }
}

/// The background work of a first frame to show (natively; on the web the platform's loop pumps the presenter
/// between frames, which a wait for it would hold).
fn first_frame_work() -> Option<kompoz_coroutines::BackgroundWork> {
    (!cfg!(target_family = "wasm")).then(kompoz_coroutines::BackgroundWork::begin)
}

fn lock<T>(m: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

/// Milliseconds of the monotonic clock (kompoz-runtime's: the page's `performance.now()` on the web).
fn web_now() -> f64 {
    use std::sync::OnceLock;
    static START: OnceLock<kompoz_runtime::clock::Instant> = OnceLock::new();
    START.get_or_init(kompoz_runtime::clock::Instant::now).elapsed().as_secs_f64() * 1000.0
}

fn run(shared: &Shared) {
    loop {
        let next = step(shared);
        let mut c = lock(&shared.control);
        if c.stop {
            return;
        }
        if let Some(Next::Wait(d)) = next
            && c.seek.is_none()
        {
            c = shared.wake.wait_timeout(c, d.min(POLL)).map(|r| r.0).unwrap_or_else(|e| e.into_inner().0);
            if c.stop {
                return;
            }
        }
        if next.is_none() {
            return;
        }
    }
}

/// One step: a seek asked for, a frame decoded, the frames due shown. None once stopped.
fn step(shared: &Shared) -> Option<Next> {
    let mut c = lock(&shared.control);
    if c.stop {
        return None;
    }
    let seek = c.seek.take().map(|seek| (seek, c.seek_work.take()));
    // (the pipeline's lock taken before the control's is let go: a seek's work goes from one to the other at once)
    let mut guard = lock(&shared.pipeline);
    drop(c);
    let p = guard.as_mut()?;
    if let Some(((us, exact, n), work)) = seek {
        if work.is_some() {
            p.first_frame = work; // (the work of an earlier first frame not shown: done with this one's)
        }
        p.queue.clear();
        p.before_target = None;
        p.decoder.reset();
        let key = p.source.seek(us);
        p.ended = false;
        p.ended_told = false;
        p.to_key = true;
        p.seeking = Some((if exact { us } else { key.unwrap_or(us).min(us) }, n));
    }
    let mut next = p.decode(shared);
    if p.present(shared) {
        next = Next::Work;
    }
    Some(next)
}

impl Pipeline {
    /// Decodes a coded frame if frames are wanted.
    fn decode(&mut self, shared: &Shared) -> Next {
        if self.ended || self.queue.len() >= AHEAD {
            return Next::Wait(self.wait());
        }
        let frame = match self.source.next() {
            SourceNext::Frame(f) => f,
            SourceNext::Pending => return Next::Wait(POLL),
            SourceNext::End => {
                self.decoder.drain(&mut self.out);
                self.take_out(shared);
                self.ended = true;
                return Next::Work;
            }
        };
        // (far behind the clock, nothing waiting: up to the next key frame passed over)
        if !self.to_key
            && self.seeking.is_none()
            && self.queue.is_empty()
            && !frame.key
            && let Some(now) = self.clock.now_us()
            && self.clock.rate() > 0.0
            && frame.pts_us < now - LATE_US
        {
            self.to_key = true;
        }
        if self.to_key {
            if !frame.key {
                shared.dropped.fetch_add(1, Ordering::Relaxed);
                return Next::Work;
            }
            self.decoder.reset();
            self.to_key = false;
        }
        if let Err(e) = self.decoder.decode_coded(&frame, &mut self.out) {
            (self.events)(PresenterEvent::Error(e));
            self.to_key = true;
        }
        self.take_out(shared);
        Next::Work
    }

    /// The decoder's frames into the queue (those before a seek's target aside).
    fn take_out(&mut self, shared: &Shared) {
        for f in self.out.drain(..) {
            shared.decoded.fetch_add(1, Ordering::Relaxed);
            if let Some((target, _)) = self.seeking
                && f.pts_us < target
            {
                self.before_target = Some(f);
                continue;
            }
            self.queue.push_back(f);
        }
    }

    /// How long until the next frame is due.
    fn wait(&self) -> Duration {
        let rate = self.clock.rate();
        match (self.queue.front(), self.clock.now_us()) {
            (Some(f), Some(now)) if rate > 0.0 => {
                Duration::from_micros(((f.pts_us - now).max(0) as f64 / rate) as u64).min(POLL)
            }
            _ => POLL,
        }
    }

    fn show(&mut self, f: DecodedFrame, shared: &Shared) {
        let size = f.frame.display_size;
        if self.size != Some(size) {
            self.size = Some(size);
            (self.events)(PresenterEvent::Size(size.0, size.1));
        }
        shared.displayed_us.store(f.pts_us, Ordering::Release);
        shared.has_displayed.store(true, Ordering::Release);
        shared.shown.fetch_add(1, Ordering::Relaxed);
        self.output.publish_video(Arc::new(f.frame));
    }

    /// Shows what is due; whether it did anything.
    fn present(&mut self, shared: &Shared) -> bool {
        if let Some((target, n)) = self.seeking {
            // (the first frame after a seek at once; at the end without one past the target, the last before it; a
            // target between two frames shows the one on screen then, the one before it)
            let first = match self.queue.pop_front() {
                Some(f) if f.pts_us > target && self.before_target.is_some() => {
                    self.queue.push_front(f);
                    self.before_target.take().expect("just looked at")
                }
                Some(f) => f,
                None if self.ended => match self.before_target.take() {
                    Some(f) => f,
                    None => {
                        self.seeking = None;
                        let told = self.tell_end();
                        self.first_frame = None; // (nothing to show: the end told first)
                        return told;
                    }
                },
                None => return false,
            };
            self.before_target = None;
            self.seeking = None;
            let pts_us = first.pts_us;
            self.show(first, shared);
            (self.events)(PresenterEvent::Shown { pts_us, seek: n });
            self.first_frame = None; // (on the output, its events told: no longer waited for)
            return true;
        }
        let Some(now) = self.clock.now_us() else { return false };
        let mut due = None;
        while self.queue.front().is_some_and(|f| f.pts_us <= now) {
            if due.replace(self.queue.pop_front()).flatten().is_some() {
                shared.dropped.fetch_add(1, Ordering::Relaxed);
            }
        }
        if let Some(Some(f)) = due {
            self.show(f, shared);
            return true;
        }
        if self.ended && self.queue.is_empty() {
            return self.tell_end();
        }
        false
    }

    fn tell_end(&mut self) -> bool {
        if self.ended_told {
            return false;
        }
        self.ended_told = true;
        (self.events)(PresenterEvent::Ended);
        true
    }
}
