//! What the platform's engine says of a media KompozR's own reader doesn't know: opened in a session that is never
//! played, silent, its description, its tracks and its first frame's colours taken, then released.

use super::{DynamicRange, MediaProbe, ProbedAudioTrack, ProbedSubtitleTrack, ProbedVideo};
use crate::engine::{
    GpuVideoFrame, Job, MediaInfo, OutputChange, PlaybackEngine, PlaybackSession, SerialQueue, SessionEvent,
    SessionListener, VideoOutput,
};
use crate::types::{MediaTrack, TrackType};
use kompoz_coroutines::sync::Mutex;
use kompoz_coroutines::with_timeout_or_null;
use kompoz_graphics::video::{ColorTransfer, VideoColor};
use std::cell::RefCell;
use std::collections::BTreeMap;
use std::rc::Rc;
use std::sync::Arc;
use std::task::Poll;
use std::time::Duration;

/// How long a session has to open.
const OPENING: Duration = Duration::from_secs(15);
/// How long its tracks and its first frame have to come once it is open.
const SETTLING: Duration = Duration::from_secs(2);

kompoz_runtime::tls::thread_local! {
    /// One session at a time: a list probing hundreds of files doesn't open hundreds of decoders.
    static ONE: Mutex = Mutex::new(false);
}

/// The lock, given back however the probe ends.
struct Turn(Mutex);

impl Drop for Turn {
    fn drop(&mut self) {
        self.0.unlock(None);
    }
}

/// An open session, released however the probe ends (its coroutine cancelled too).
struct Opened {
    session: Rc<dyn PlaybackSession>,
    queue: Arc<SerialQueue>,
}

impl Drop for Opened {
    fn drop(&mut self) {
        self.session.release();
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

/// Opens `uri` with `engine`: what it is, none when it can't be opened in time.
pub async fn probe(
    engine: Rc<dyn PlaybackEngine>,
    uri: String,
    headers: BTreeMap<String, String>,
) -> Option<MediaProbe> {
    let one = ONE.with(Mutex::clone);
    one.lock(None).await;
    let _turn = Turn(one);
    let queue = Arc::new(SerialQueue::default());
    let session = engine.open(&uri, SessionListener::new(0, queue.clone()), &headers);
    session.set_volume(0.0);
    let output = session.video_output();
    let opened = Rc::new(Opened { session, queue });
    let said = Rc::new(RefCell::new(Said::default()));
    let wait = |limit: Duration, done: fn(&Said) -> bool| {
        let (opened, said, output) = (opened.clone(), said.clone(), output.clone());
        with_timeout_or_null(limit, move |_| async move { listen(&opened.queue, output.as_ref(), &said, done).await })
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
