//! (stage 18) KompozR's own video decoders inside Media Foundation: a decoder transform of ours (an `IMFTransform`,
//! synchronous, software) for AV1, VP9 and VP8 (`MFVideoFormat_AV1`, `_VP90`, `_VP80`) running kompoz-media-engine's
//! [`SoftwareVideoDecoder`], registered in the process (`MFTRegisterLocal`, `MFT_CATEGORY_VIDEO_DECODER`) so that
//! the media engine's pipeline and the thumbnails' source reader pick it like any decoder Windows has.
//!
//! Which streams it takes follows the players' [`ExtensionRendererMode`]: `ON` (the default) those Windows has no
//! decoder of (`MFTEnumEx` finds none: no AV1 Video Extension, no VP9 Video Extensions from the Store, no GPU decoding
//! them) and (stage 18) those Windows' decoders take but don't decode right — 4:2:2, 4:4:0, 4:4:4, G, B, R planes,
//! 12 bits, AV1's 10-bit luma alone (their headers read as the session opens: [`pack::windows_decodes`]) —,
//! `PREFER` all (ours first: `MFTEnumEx` lists the MFTs registered in the process before every other — hardware,
//! Store and system ones — and the media engine's topology tries them in that order), `OFF` none. A registration is
//! the process's (Media Foundation has nothing narrower): each engine holds one ([`Registration`]; `ON` and `PREFER`
//! register all three) and a codec is registered while any engine alive wants ours for it.
//!
//! (stage 18) The choice is each player's all the same: a session's media source is made by the media engine's
//! extension of ours ([`SessionExtension`], `MF_MEDIA_ENGINE_EXTENSION`), which tags its streams' media types with
//! the session ([`KOMPOZ_SESSION`]: a [`SessionLink`]'s token). The transform refuses an input type
//! (`SetInputType`: the topology then tries the next decoder) unless that session's mode uses ours for the codec —
//! two players with different modes at once each get their own. Types no session tagged (a thumbnail's source
//! reader) are taken whenever the codec is registered.
//!
//! A session's frames also go to it as decoded ([`SessionLink::frame_at`], by their time): the session shows those
//! instead of the media engine's conversion of the samples (its video processor knows only the colours Media
//! Foundation has names for, and gets 12-bit RGB as 10 bits, 4:4:0 and the 4:2:0 fallbacks' chroma averaged) — the
//! exact colours (YCgCo, ICtCp, ST 2085, chromaticity-derived matrices, film primaries, BT.1361's curve...), every
//! layout as it is, and each frame's dynamic HDR metadata (AV1's HDR10+ or Dolby Vision level 1).
//!
//! What it gives (see [`media_decoder_pack`](super::decoder_pack)): NV12, P010 or P016 for 4:2:0 at 8, 10 or
//! 12 bits (and luma alone), YUY2 / Y210 / Y216 for 4:2:2 and AYUV / Y416 for 4:4:4 and 4:4:0 (each with the 4:2:0
//! one of its depth after it), RGB32 / A2R10G10B10 for G, B, R planes; the colours as the output type's attributes
//! (primaries, transfer, matrix, range, chroma siting, HDR10's static metadata). Its output type is first a guess
//! from the input's; the first frame decoded (and any whose layout, size or colours change) is announced with
//! `MF_E_TRANSFORM_STREAM_CHANGE`, as Windows' own decoders do. Each frame is copied into a buffer of Media
//! Foundation's and the decoder's pooled frame given back at once.
//!
//! Times: the input samples' (100 ns units) go through the decoder unchanged (it carries them, opaque, to the
//! frames it gives), their durations remembered by time. Flushes (seeks) reset the decoder, drains give what it
//! holds back (AV1 decodes a few frames ahead on its threads).
//!
//! An FFI module: what Media Foundation passes is raw; each `unsafe` block says why it holds.

#![allow(unsafe_code)]

use super::decoder_pack::{self as pack, OutFormat, Planes};
use super::video_tap::VideoFacts;
use ::windows::Win32::Foundation::{CLASS_E_NOAGGREGATION, E_INVALIDARG, E_NOTIMPL, E_POINTER, SIZE};
use ::windows::Win32::Media::MediaFoundation::*;
use ::windows::Win32::System::Com::{CoTaskMemFree, IClassFactory, IClassFactory_Impl};
use ::windows_core::{BOOL, Error, GUID, IUnknown, Interface, Ref, Result, implement, w};
use kompoz_media_engine::software_video::{DecodedFrame, SoftwareVideoDecoder, StreamHints, VideoCodec};
use kompoz_media_engine::{
    ColorRange, ExtensionRendererMode, GpuVideoFrame, VideoBuffer, VideoColor, VideoPixelFormat, YCbCrMatrix,
};
use std::collections::VecDeque;
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, OnceLock, Weak};

/// (stage 18) How many times a transform of ours took a stream to decode (its input type set) in this process:
/// [`kompoz_decoders_opened`](super::player::kompoz_decoders_opened).
pub(super) static OPENED: AtomicU64 = AtomicU64::new(0);

/// The codecs the transform decodes, in the order of [`codec_index`].
const CODECS: [VideoCodec; 3] = [VideoCodec::Av1, VideoCodec::Vp9, VideoCodec::Vp8];

fn codec_index(codec: VideoCodec) -> Option<usize> {
    CODECS.iter().position(|&c| c == codec)
}

/// A codec's Media Foundation subtype.
fn subtype(codec: VideoCodec) -> GUID {
    match codec {
        VideoCodec::Av1 => MFVideoFormat_AV1,
        VideoCodec::Vp9 => MFVideoFormat_VP90,
        _ => MFVideoFormat_VP80,
    }
}

/// (stage 18) The subtype a session's stream of `codec` is given where KompozR's decoder is to decode it
/// ([`tag_source`]): only ours is registered for it, so the media engine's topology takes ours for that session and
/// Windows' decoders for the others. (A decoder of ours registered for the codec's own subtype and refusing a
/// session's type doesn't send the topology on to the next decoder: the session fails with MF_E_INVALIDMEDIATYPE —
/// seen on Windows 11 —, so the codec's own subtype is registered only where Windows has no decoder of it.)
pub(super) fn own_subtype(codec: VideoCodec) -> GUID {
    GUID::from_u128(0x6b6f6d70_6f7a_5201_8000_000000000000 + codec_index(codec).unwrap_or(0) as u128)
}

/// The codec's own subtype of `subtype` (ours given back as the codec's: what the stream is).
pub(super) fn public_subtype(subtype: GUID) -> GUID {
    CODECS.into_iter().find(|&c| own_subtype(c) == subtype).map_or(subtype, self::subtype)
}

/// An output format's Media Foundation subtype.
fn out_subtype(format: OutFormat) -> GUID {
    match format {
        OutFormat::Nv12 => MFVideoFormat_NV12,
        OutFormat::P010 => MFVideoFormat_P010,
        OutFormat::P016 => MFVideoFormat_P016,
        OutFormat::Yuy2 => MFVideoFormat_YUY2,
        OutFormat::Y210 => MFVideoFormat_Y210,
        OutFormat::Y216 => MFVideoFormat_Y216,
        OutFormat::Ayuv => MFVideoFormat_AYUV,
        OutFormat::Y416 => MFVideoFormat_Y416,
        OutFormat::Rgb32 => MFVideoFormat_RGB32,
        OutFormat::A2r10g10b10 => MFVideoFormat_A2R10G10B10,
    }
}

const OUT_FORMATS: [OutFormat; 10] = [
    OutFormat::Nv12,
    OutFormat::P010,
    OutFormat::P016,
    OutFormat::Yuy2,
    OutFormat::Y210,
    OutFormat::Y216,
    OutFormat::Ayuv,
    OutFormat::Y416,
    OutFormat::Rgb32,
    OutFormat::A2r10g10b10,
];

// ---- Windows' own decoders ----

/// Whether Windows has a decoder of `codec` of its own (a system, Store or hardware MFT; ours, registered in the
/// process, not counted), asked once per process.
pub(super) fn system_decoder(codec: VideoCodec) -> bool {
    static FOUND: OnceLock<[bool; 3]> = OnceLock::new();
    let found = FOUND.get_or_init(|| CODECS.map(enumerate_system_decoders));
    codec_index(codec).is_some_and(|i| found[i])
}

fn enumerate_system_decoders(codec: VideoCodec) -> bool {
    let input = MFT_REGISTER_TYPE_INFO { guidMajorType: MFMediaType_Video, guidSubtype: subtype(codec) };
    let flags = MFT_ENUM_FLAG(
        MFT_ENUM_FLAG_SYNCMFT.0 | MFT_ENUM_FLAG_ASYNCMFT.0 | MFT_ENUM_FLAG_HARDWARE.0 | MFT_ENUM_FLAG_SORTANDFILTER.0,
    );
    let mut list: *mut Option<IMFActivate> = std::ptr::null_mut();
    let mut count = 0u32;
    // SAFETY: the enumeration's array (CoTaskMemAlloc'd, `count` activation objects) read, each released, the array
    // freed.
    unsafe {
        if MFTEnumEx(MFT_CATEGORY_VIDEO_DECODER, flags, Some(&input), None, &mut list, &mut count).is_err() {
            return false;
        }
        if !list.is_null() {
            for i in 0..count as usize {
                drop(std::ptr::read(list.add(i)));
            }
            CoTaskMemFree(Some(list as *const _));
        }
    }
    count > 0
}

// ---- Sessions (stage 18) ----

/// The media type attribute (UINT64) naming the session whose media source made the type: a [`SessionLink`]'s
/// token.
pub(super) const KOMPOZ_SESSION: GUID = GUID::from_u128(0x6b6f6d70_6f7a_5200_8000_73657373696f);

/// How many frames a session keeps of what its decoder gave (the media engine holds a few decoded samples ahead).
const KEPT_FRAMES: usize = 8;

/// A session as KompozR's transforms see it: its mode, and the frames they decoded for it by their time (100 ns
/// units, the samples'), until the session shows them.
pub(super) struct SessionLink {
    pub(super) token: u64,
    pub(super) mode: ExtensionRendererMode,
    /// Each with its time, and whether a flush came after it (decoded before a seek or a loop's restart: taken only
    /// at its own time — the media engine may still show it —, let go of once a newer one is).
    frames: Mutex<VecDeque<(i64, Arc<GpuVideoFrame>, bool)>>,
    /// (stage 18) What the session's file's container says: the HDR10+ beside each coded frame (Matroska's
    /// BlockAdditional, VP9's in WebM), which Media Foundation's sources drop — given to the decoder with its frame.
    color: Mutex<Option<crate::color::MediaColor>>,
    /// How many input types of its a transform of ours took (tests).
    #[allow(dead_code)]
    pub(super) taken: AtomicU64,
    /// (stage 18) A video decoder of ours decodes its picture (its frames come from it, not from the video effect's
    /// copies of Windows' decoder's: [`media_video_tap`](super::video_tap)).
    own_video: AtomicBool,
    /// (stage 18) The video stream's transfer as its source says it (Media Foundation's enum; 0 unknown), once the
    /// session is ready: the video effect's, where a decoder's output type doesn't say it.
    stream_transfer: AtomicU32,
    /// (stage 18) Whether Windows' decoders decode the session's video right, as its headers say
    /// ([`pack::windows_decodes`]): `ON` has ours decode it where they don't.
    windows_decodes: AtomicBool,
    /// (stage 18) What the video stream is as its own headers and container say (read as the session opens): what
    /// the video effect takes Windows' decoders' frames as.
    stream: Mutex<Option<VideoFacts>>,
    /// (stage 18) The video effect keeps Windows' decoder's frames for the session (a format it reads): the session
    /// shows them, never the engine's conversion of them.
    tapping: AtomicBool,
    /// (stage 18) When the session last had a frame: the player falls back to the engine's frame when the decoder
    /// stops giving them ([`SessionLink::pushed_since`]).
    last_push: Mutex<Option<std::time::Instant>>,
    /// The media sources the session's extension made (one per source the engine opened: its first, each variant
    /// opened again), those not shut down yet: shut down by a release whose engine doesn't shut down in time.
    sources: Mutex<Vec<SessionSource>>,
}

/// A media source the session's extension made.
struct SessionSource(IMFMediaSource);
// SAFETY: Media Foundation's media sources are free-threaded.
unsafe impl Send for SessionSource {}

static LINKS: Mutex<Vec<(u64, Weak<SessionLink>)>> = Mutex::new(Vec::new());

impl SessionLink {
    /// A session's link, findable by its token while it lives.
    pub(super) fn new(mode: ExtensionRendererMode) -> Arc<SessionLink> {
        static NEXT: AtomicU64 = AtomicU64::new(1);
        let token = NEXT.fetch_add(1, Ordering::Relaxed);
        let link = Arc::new(SessionLink {
            token,
            mode,
            frames: Mutex::new(VecDeque::new()),
            color: Mutex::new(None),
            taken: AtomicU64::new(0),
            own_video: AtomicBool::new(false),
            stream_transfer: AtomicU32::new(0),
            windows_decodes: AtomicBool::new(true),
            stream: Mutex::new(None),
            tapping: AtomicBool::new(false),
            last_push: Mutex::new(None),
            sources: Mutex::new(Vec::new()),
        });
        let mut links = LINKS.lock().unwrap_or_else(|e| e.into_inner());
        links.retain(|(_, l)| l.strong_count() > 0);
        links.push((token, Arc::downgrade(&link)));
        link
    }

    /// A media source the session's extension made, kept to be shut down by a release that can't wait on its engine
    /// (those already shut down let go of).
    fn add_source(&self, source: &IMFMediaSource) {
        let mut sources = self.sources.lock().unwrap_or_else(|e| e.into_inner());
        // SAFETY: a getter of live media sources (one shut down answers MF_E_SHUTDOWN).
        sources.retain(|s| unsafe { s.0.GetCharacteristics() }.is_ok());
        sources.push(SessionSource(source.clone()));
    }

    /// The session's media sources shut down (Media Foundation's way out of a media session stuck on its source: its
    /// operations in flight end with `MF_E_SHUTDOWN`, so the session's close and shutdown can finish); how many.
    pub(super) fn shut_down_sources(&self) -> usize {
        let sources = std::mem::take(&mut *self.sources.lock().unwrap_or_else(|e| e.into_inner()));
        for s in &sources {
            // SAFETY: a live media source, shut down once here (again: MF_E_SHUTDOWN, harmless).
            let _ = unsafe { s.0.Shutdown() };
        }
        sources.len()
    }

    /// (stage 18) That Windows' decoders don't decode the session's video right (its layout: 4:4:4, 12 bits...).
    pub(super) fn set_windows_decodes(&self, decodes: bool) {
        self.windows_decodes.store(decodes, Ordering::Release);
    }

    /// (stage 18) Whether the session's mode has ours decode its video of `codec`.
    fn uses_ours(&self, codec: VideoCodec) -> bool {
        let windows = system_decoder(codec) && self.windows_decodes.load(Ordering::Acquire);
        self.mode.uses_ours(windows, codec.decodes())
    }

    /// (stage 18) What the session's file's container says, for its frames' decoder.
    pub(super) fn set_color(&self, color: crate::color::MediaColor) {
        *self.color.lock().unwrap_or_else(|e| e.into_inner()) = Some(color);
    }

    /// The HDR10+ carried beside the coded frame at `time` (100 ns units) in the session's file.
    fn beside(&self, time: i64) -> Option<kompoz_video::DynamicHdr> {
        let color = self.color.lock().unwrap_or_else(|e| e.into_inner()).clone();
        color.and_then(|c| c.beside(time / 10))
    }

    fn of_token(token: u64) -> Option<Arc<SessionLink>> {
        let links = LINKS.lock().unwrap_or_else(|e| e.into_inner());
        links.iter().find(|(t, _)| *t == token).and_then(|(_, l)| l.upgrade())
    }

    /// The link a media type names, if its session is alive.
    pub(super) fn of_type(t: &IMFMediaType) -> Option<Arc<SessionLink>> {
        // SAFETY: a getter of a live media type.
        unsafe { t.GetUINT64(&KOMPOZ_SESSION) }.ok().and_then(SessionLink::of_token)
    }

    /// (stage 18) Whether a video decoder of ours decodes the session's picture.
    pub(super) fn own_video(&self) -> bool {
        self.own_video.load(Ordering::Acquire)
    }

    /// (stage 18) The video stream's transfer (Media Foundation's enum; 0 unknown).
    pub(super) fn stream_transfer(&self) -> u32 {
        self.stream_transfer.load(Ordering::Acquire)
    }

    /// (stage 18) What the video stream's source says its transfer is.
    pub(super) fn set_stream_transfer(&self, transfer: u32) {
        self.stream_transfer.store(transfer, Ordering::Release);
    }

    /// (stage 18) What the video stream is as its own headers say (none: not read).
    pub(super) fn set_stream_facts(&self, facts: Option<VideoFacts>) {
        *self.stream.lock().unwrap_or_else(|e| e.into_inner()) = facts;
    }

    /// (stage 18) What the video stream is as its own headers say, if they were read.
    pub(super) fn stream_facts(&self) -> Option<VideoFacts> {
        *self.stream.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// (stage 18) Whether the video effect keeps the decoder's frames for the session.
    pub(super) fn set_tapping(&self, tapping: bool) {
        self.tapping.store(tapping, Ordering::Release);
    }

    /// (stage 18) Whether the session's frames come from the link (a decoder of ours, or the video effect's copies of
    /// Windows' decoder's): where none is there for a time, the session holds the last it showed rather than show the
    /// engine's conversion.
    pub(super) fn supplies_frames(&self) -> bool {
        self.own_video() || self.tapping.load(Ordering::Acquire)
    }

    /// A frame decoded for the session, shown at `time` (100 ns units), kept until it is shown.
    pub(super) fn push(&self, time: i64, frame: Arc<GpuVideoFrame>) {
        let mut frames = self.frames.lock().unwrap_or_else(|e| e.into_inner());
        if frames.len() >= KEPT_FRAMES {
            frames.pop_front();
        }
        frames.push_back((time, frame, false));
        *self.last_push.lock().unwrap_or_else(|e| e.into_inner()) = Some(std::time::Instant::now());
    }

    /// (stage 18) Whether the session has had a frame since `since` (the player waiting on one for a time it has
    /// none for).
    pub(super) fn pushed_since(&self, since: std::time::Instant) -> bool {
        self.last_push.lock().unwrap_or_else(|e| e.into_inner()).is_some_and(|t| t >= since)
    }

    /// A flush (a seek, a loop's restart): what was kept is of the media before it — shown only at its own time (the
    /// media engine shows a loop's last frame after the flush of its restart), let go of once a newer frame is.
    pub(super) fn flushed(&self) {
        for frame in self.frames.lock().unwrap_or_else(|e| e.into_inner()).iter_mut() {
            frame.2 = true;
        }
    }

    /// The frame shown at `time` (100 ns units: what the media engine's `OnVideoStreamTick` says), taken with those
    /// kept before it: the latest at or before it (within a millisecond), if its decoder gave one; one from before a
    /// flush only at its own time. (Times kept needn't rise: a loop's start comes after its end.)
    pub(super) fn frame_at(&self, time: i64) -> Option<Arc<GpuVideoFrame>> {
        let mut frames = self.frames.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(i) = frames.iter().position(|(t, _, flushed)| *flushed && (t - time).abs() <= 10_000) {
            let frame = frames[i].1.clone();
            frames.retain(|(_, _, flushed)| !flushed);
            return Some(frame);
        }
        let due = |t: i64| t <= time + 10_000;
        let kept: Vec<usize> = (0..frames.len()).filter(|&i| !frames[i].2).collect();
        let first = kept.iter().position(|&i| due(frames[i].0))?;
        // (from the first due, on while they rise and are due: a loop's start isn't its end's successor)
        let mut last = first;
        while kept.get(last + 1).is_some_and(|&i| due(frames[i].0) && frames[i].0 >= frames[kept[last]].0) {
            last += 1;
        }
        let frame = frames[kept[last]].1.clone();
        frames.drain(..=kept[last]);
        frames.retain(|(_, _, flushed)| !flushed);
        Some(frame)
    }
}

/// The media engine's extension of a session: it makes the engine's byte streams and media sources (as Media
/// Foundation's source resolver does), each media source's streams' types tagged with the session's token.
#[implement(IMFMediaEngineExtension)]
pub(super) struct SessionExtension {
    token: u64,
}

impl SessionExtension {
    pub(super) fn of(link: &SessionLink) -> IMFMediaEngineExtension {
        SessionExtension { token: link.token }.into()
    }
}

/// Every media type of a source's streams tagged with `token` (the presentation descriptors a source makes share
/// its stream descriptors, and their types: the media engine's topology reads these).
pub(super) fn tag_source(source: &IMFMediaSource, token: u64) -> Result<()> {
    let link = SessionLink::of_token(token);
    // SAFETY: the source's descriptors and their media types, live COM objects, read and set.
    unsafe {
        let pd = source.CreatePresentationDescriptor()?;
        for i in 0..pd.GetStreamDescriptorCount()? {
            let mut selected = BOOL(0);
            let mut sd = None;
            pd.GetStreamDescriptorByIndex(i, &mut selected, &mut sd)?;
            let Some(handler) = sd.and_then(|sd| sd.GetMediaTypeHandler().ok()) else { continue };
            for k in 0..handler.GetMediaTypeCount().unwrap_or(0) {
                if let Ok(t) = handler.GetMediaTypeByIndex(k) {
                    tag(&t, link.as_deref(), token)?;
                }
            }
            if let Ok(t) = handler.GetCurrentMediaType() {
                tag(&t, link.as_deref(), token)?;
            }
        }
    }
    Ok(())
}

/// A stream's type tagged with its session's `token`; (stage 18) a video of a codec the session has ours decode given
/// our subtype ([`own_subtype`]).
fn tag(t: &IMFMediaType, link: Option<&SessionLink>, token: u64) -> Result<()> {
    // SAFETY: getters and setters of a live media type.
    unsafe {
        t.SetUINT64(&KOMPOZ_SESSION, token)?;
        let codec = t.GetGUID(&MF_MT_SUBTYPE).ok().and_then(|g| CODECS.into_iter().find(|&c| subtype(c) == g));
        if let (Some(link), Some(codec)) = (link, codec)
            && link.uses_ours(codec)
        {
            t.SetGUID(&MF_MT_SUBTYPE, &own_subtype(codec))?;
        }
    }
    Ok(())
}

/// What the media engine asks the extension for, made as its own resolver makes it.
///
/// # Safety
/// The arguments are the media engine's live objects.
unsafe fn create_object(
    url: &::windows_core::BSTR,
    stream: Option<&IMFByteStream>,
    kind: MF_OBJECT_TYPE,
    token: u64,
) -> Result<IUnknown> {
    // SAFETY: a resolver of our own, called as the media engine's would be; the source tagged.
    unsafe {
        let resolver = MFCreateSourceResolver()?;
        // (a file's URL as its path: what every resolver reads, wine's too)
        let url = url.to_string();
        let url = match url.strip_prefix("file:").and(kompoz_media_engine::http::local_path(&url)) {
            Some(path) => ::windows_core::HSTRING::from(path.display().to_string().replace('/', "\\")),
            None => ::windows_core::HSTRING::from(url),
        };
        let (mut made, mut object) = (MF_OBJECT_INVALID, None);
        let read = MF_RESOLUTION_READ.0 | MF_RESOLUTION_CONTENT_DOES_NOT_HAVE_TO_MATCH_EXTENSION_OR_MIME_TYPE.0;
        if kind == MF_OBJECT_BYTESTREAM {
            resolver.CreateObjectFromURL(
                &url,
                (MF_RESOLUTION_BYTESTREAM.0 | read) as u32,
                None,
                &mut made,
                &mut object,
            )?;
        } else if let Some(stream) = stream {
            let flags = (MF_RESOLUTION_MEDIASOURCE.0 | read) as u32;
            resolver.CreateObjectFromByteStream(stream, &url, flags, None, &mut made, &mut object)?;
        } else {
            resolver.CreateObjectFromURL(
                &url,
                (MF_RESOLUTION_MEDIASOURCE.0 | read) as u32,
                None,
                &mut made,
                &mut object,
            )?;
        }
        let object = object.ok_or_else(|| Error::from(MF_E_UNSUPPORTED_BYTESTREAM_TYPE))?;
        if let Ok(source) = object.cast::<IMFMediaSource>() {
            tag_source(&source, token)?;
            if let Some(link) = SessionLink::of_token(token) {
                link.add_source(&source);
            }
        }
        Ok(object)
    }
}

/// A raw COM pointer carried to the thread that answers (the objects are Media Foundation's free-threaded ones).
struct Carried<T>(T);
// SAFETY: Media Foundation's callbacks, states and byte streams are free-threaded.
unsafe impl<T> Send for Carried<T> {}

impl<T> Carried<T> {
    fn into_inner(self) -> T {
        self.0
    }
}

impl IMFMediaEngineExtension_Impl for SessionExtension_Impl {
    fn CanPlayType(&self, _: BOOL, _: &::windows_core::BSTR) -> Result<MF_MEDIA_ENGINE_CANPLAY> {
        // (what the engine itself answers counts)
        Ok(MF_MEDIA_ENGINE_CANPLAY_NOT_SUPPORTED)
    }

    fn BeginCreateObject(
        &self,
        url: &::windows_core::BSTR,
        stream: Ref<IMFByteStream>,
        kind: MF_OBJECT_TYPE,
        cookie: ::windows_core::OutRef<IUnknown>,
        callback: Ref<IMFAsyncCallback>,
        state: Ref<IUnknown>,
    ) -> Result<()> {
        let _ = cookie.write(None);
        let callback = callback.ok()?.clone();
        let carried = Carried((url.clone(), stream.cloned(), kind, self.token, callback, state.cloned()));
        // (made on a thread of its own, as Media Foundation's resolver does asynchronously: opening a network
        // source takes a while)
        std::thread::Builder::new()
            .name("kompoz-media-source".into())
            .spawn(move || {
                let (url, stream, kind, token, callback, state) = carried.into_inner();
                // SAFETY: the engine's objects (held), Media Foundation's async result made and invoked once; the
                // thread in COM's multithreaded apartment.
                unsafe {
                    let _ = ::windows::Win32::System::Com::CoInitializeEx(
                        None,
                        ::windows::Win32::System::Com::COINIT_MULTITHREADED,
                    );
                    let made = create_object(&url, stream.as_ref(), kind, token);
                    let object = made.as_ref().ok();
                    if let Ok(result) = MFCreateAsyncResult(object, &callback, state.as_ref()) {
                        if let Err(e) = &made {
                            let _ = result.SetStatus(e.code());
                        }
                        let _ = MFInvokeCallback(&result);
                    }
                }
            })
            .map_err(|_| Error::from(E_POINTER))?;
        Ok(())
    }

    fn CancelObjectCreation(&self, _: Ref<IUnknown>) -> Result<()> {
        Ok(())
    }

    fn EndCreateObject(&self, result: Ref<IMFAsyncResult>) -> Result<IUnknown> {
        let result = result.ok()?;
        // SAFETY: the async result made above: its status, then its object.
        unsafe {
            result.GetStatus()?;
            result.GetObject()
        }
    }
}

// ---- Registration ----

struct Registry {
    /// Each codec's factory while it is registered.
    factories: [Option<IClassFactory>; 3],
    /// How many engines want ours for each codec.
    users: [usize; 3],
    /// How many of them have ours decode every stream of the codec ([`pack::takes_every`]): what a type of no
    /// session's (a thumbnail's source reader) is taken by.
    every: [usize; 3],
}

// SAFETY: the factories are our own free-threaded objects; the registry is only touched under its lock.
unsafe impl Send for Registry {}

static REGISTRY: Mutex<Registry> = Mutex::new(Registry { factories: [None, None, None], users: [0; 3], every: [0; 3] });

fn registry() -> MutexGuard<'static, Registry> {
    REGISTRY.lock().unwrap_or_else(|e| e.into_inner())
}

/// An engine's want of KompozR's decoders: its codecs registered while it lives (module docs).
pub(super) struct Registration {
    codecs: Vec<VideoCodec>,
    /// Those it has ours decode every stream of.
    every: Vec<VideoCodec>,
}

impl Registration {
    /// Registers what `mode` asks for (Media Foundation started).
    pub(super) fn new(mode: ExtensionRendererMode) -> Registration {
        let codecs = pack::registered_codecs(mode);
        let mut r = registry();
        let mut every = Vec::new();
        for &codec in &codecs {
            let Some(i) = codec_index(codec) else { continue };
            r.users[i] += 1;
            if pack::takes_every(mode, codec, system_decoder(codec)) {
                r.every[i] += 1;
                every.push(codec);
            }
            if r.factories[i].is_none() {
                let factory: IClassFactory = DecoderFactory { codec }.into();
                // (ours for the sessions given our subtype; the codec's own too where Windows has no decoder of it)
                let mut input =
                    vec![MFT_REGISTER_TYPE_INFO { guidMajorType: MFMediaType_Video, guidSubtype: own_subtype(codec) }];
                if !system_decoder(codec) {
                    input
                        .push(MFT_REGISTER_TYPE_INFO { guidMajorType: MFMediaType_Video, guidSubtype: subtype(codec) });
                }
                let outputs = OUT_FORMATS
                    .map(|f| MFT_REGISTER_TYPE_INFO { guidMajorType: MFMediaType_Video, guidSubtype: out_subtype(f) });
                // SAFETY: our factory and the type arrays, read during the call.
                let registered = unsafe {
                    MFTRegisterLocal(
                        &factory,
                        &MFT_CATEGORY_VIDEO_DECODER,
                        w!("KompozR video decoder"),
                        MFT_ENUM_FLAG_SYNCMFT.0 as u32,
                        Some(&input),
                        Some(&outputs),
                    )
                };
                match registered {
                    Ok(()) => r.factories[i] = Some(factory),
                    Err(e) => kompoz_platform_sys::system::log(&format!(
                        "kompoz: media: {codec:?}'s decoder isn't registered ({e})"
                    )),
                }
            }
        }
        Registration { codecs, every }
    }

    /// Whether this registration has ours decode `codec`.
    #[cfg(test)]
    fn has(&self, codec: VideoCodec) -> bool {
        self.codecs.contains(&codec)
    }
}

impl Drop for Registration {
    fn drop(&mut self) {
        let mut r = registry();
        for &codec in &self.codecs {
            let Some(i) = codec_index(codec) else { continue };
            r.users[i] = r.users[i].saturating_sub(1);
            if self.every.contains(&codec) {
                r.every[i] = r.every[i].saturating_sub(1);
            }
            if r.users[i] == 0
                && let Some(factory) = r.factories[i].take()
            {
                // SAFETY: the factory registered above.
                let _ = unsafe { MFTUnregisterLocal(&factory) };
            }
        }
    }
}

/// Whether a picture of `mime` (a track's codec) plays under `mode`: by Windows' decoder or by ours; true for codecs
/// that aren't ours to say (Windows' own: H.264, HEVC…).
pub(super) fn plays_video(mode: ExtensionRendererMode, mime: &str) -> bool {
    match VideoCodec::of_mime(mime).filter(|c| codec_index(*c).is_some()) {
        Some(codec) => system_decoder(codec) || mode.uses_ours(false, codec.decodes()),
        None => true,
    }
}

#[implement(IClassFactory)]
struct DecoderFactory {
    codec: VideoCodec,
}

impl IClassFactory_Impl for DecoderFactory_Impl {
    fn CreateInstance(
        &self,
        outer: Ref<IUnknown>,
        riid: *const GUID,
        object: *mut *mut core::ffi::c_void,
    ) -> Result<()> {
        if object.is_null() || riid.is_null() {
            return Err(E_POINTER.into());
        }
        // SAFETY: the caller's out pointer.
        unsafe { *object = std::ptr::null_mut() };
        if outer.as_ref().is_some() {
            return Err(CLASS_E_NOAGGREGATION.into());
        }
        let transform = SoftwareDecoder::transform(self.codec);
        // SAFETY: the caller's interface id and out pointer, filled with a new reference.
        unsafe { transform.query(riid, object).ok() }
    }

    fn LockServer(&self, _: BOOL) -> Result<()> {
        Ok(())
    }
}

// ---- The transform ----

/// What the frames given are: their layout, size (visible) and colours; what the output type says.
#[derive(Clone, Copy, PartialEq, Debug)]
struct Shape {
    format: VideoPixelFormat,
    rgb: bool,
    width: u32,
    height: u32,
    color: VideoColor,
}

impl Shape {
    fn of(frame: &DecodedFrame) -> Shape {
        let f = &frame.frame;
        Shape {
            format: f.format,
            rgb: f.color.matrix == YCbCrMatrix::Identity && !f.format.is_monochrome(),
            width: f.visible.2.max(1) as u32,
            height: f.visible.3.max(1) as u32,
            color: f.color,
        }
    }

    fn formats(&self) -> Vec<OutFormat> {
        pack::out_formats(self.format, self.rgb)
    }
}

struct State {
    input: Option<IMFMediaType>,
    output: Option<IMFMediaType>,
    /// The format the output type set is.
    out_format: Option<OutFormat>,
    decoder: Option<SoftwareVideoDecoder>,
    /// The frames decoded and not yet handed out.
    frames: VecDeque<DecodedFrame>,
    /// What the output type is for (before the first frame: a guess from the input type).
    shape: Option<Shape>,
    /// The input samples' durations by time (the last few).
    durations: VecDeque<(i64, i64)>,
    /// The next sample handed out follows a flush or a discontinuity.
    discontinuity: bool,
    attributes: Option<IMFAttributes>,
    /// (stage 18) The session the input type is of (its frames go to it as decoded too).
    link: Option<Arc<SessionLink>>,
}

/// The transform (made by its factory).
#[implement(IMFTransform)]
struct SoftwareDecoder {
    codec: VideoCodec,
    state: Mutex<State>,
}

// SAFETY: the media types, attributes and samples held are Media Foundation's free-threaded objects; everything is
// behind the lock.
unsafe impl Send for SoftwareDecoder {}
// SAFETY: as above.
unsafe impl Sync for SoftwareDecoder {}

impl SoftwareDecoder {
    fn transform(codec: VideoCodec) -> IMFTransform {
        SoftwareDecoder {
            codec,
            state: Mutex::new(State {
                input: None,
                output: None,
                out_format: None,
                decoder: None,
                frames: VecDeque::new(),
                shape: None,
                durations: VecDeque::new(),
                discontinuity: false,
                attributes: None,
                link: None,
            }),
        }
        .into()
    }

    fn state(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(|e| e.into_inner())
    }
}

fn stream(id: u32) -> Result<()> {
    if id == 0 { Ok(()) } else { Err(MF_E_INVALIDSTREAMNUMBER.into()) }
}

fn pair(v: u64) -> (u32, u32) {
    ((v >> 32) as u32, v as u32)
}

/// What a compressed stream's type says of its picture: its size and the container's colours.
fn input_facts(t: &IMFMediaType) -> ((u32, u32), StreamHints) {
    // SAFETY: getters of a live media type.
    unsafe {
        let size = t.GetUINT64(&MF_MT_FRAME_SIZE).map(pair).unwrap_or((0, 0));
        let get = |key: &GUID| t.GetUINT32(key).unwrap_or(0);
        let hints = StreamHints {
            h273: pack::h273_of_mf(get(&MF_MT_VIDEO_PRIMARIES), get(&MF_MT_TRANSFER_FUNCTION), get(&MF_MT_YUV_MATRIX)),
            ..StreamHints::default()
        };
        (size, hints)
    }
}

/// The configuration the container keeps for the stream (AV1's `av1C`, in MF_MT_MPEG_SEQUENCE_HEADER), if any.
fn config_of(t: &IMFMediaType) -> Vec<u8> {
    // SAFETY: a blob of a live media type, copied out.
    unsafe {
        let Ok(n) = t.GetBlobSize(&MF_MT_MPEG_SEQUENCE_HEADER) else { return Vec::new() };
        let mut data = vec![0; n as usize];
        if t.GetBlob(&MF_MT_MPEG_SEQUENCE_HEADER, &mut data, None).is_err() {
            return Vec::new();
        }
        data
    }
}

/// The output type of `format` for frames of `shape`, the input type's frame rate, pixel aspect ratio and rotation
/// carried over.
fn output_type(shape: &Shape, format: OutFormat, input: Option<&IMFMediaType>) -> Result<IMFMediaType> {
    let (w, h) = format.frame_size(shape.width, shape.height);
    let bits = shape.format.code_scale().0;
    let color = pack::mf_color(&shape.color, format, bits);
    // SAFETY: a new media type, its attributes set; the input type's read.
    unsafe {
        let t = MFCreateMediaType()?;
        t.SetGUID(&MF_MT_MAJOR_TYPE, &MFMediaType_Video)?;
        t.SetGUID(&MF_MT_SUBTYPE, &out_subtype(format))?;
        t.SetUINT64(&MF_MT_FRAME_SIZE, (u64::from(w) << 32) | u64::from(h))?;
        t.SetUINT32(&MF_MT_DEFAULT_STRIDE, format.stride(w))?;
        t.SetUINT32(&MF_MT_SAMPLE_SIZE, format.image_bytes(w, h) as u32)?;
        t.SetUINT32(&MF_MT_FIXED_SIZE_SAMPLES, 1)?;
        t.SetUINT32(&MF_MT_ALL_SAMPLES_INDEPENDENT, 1)?;
        t.SetUINT32(&MF_MT_INTERLACE_MODE, MFVideoInterlace_Progressive.0 as u32)?;
        if (w, h) != (shape.width, shape.height) {
            let area = MFVideoArea {
                OffsetX: MFOffset::default(),
                OffsetY: MFOffset::default(),
                Area: SIZE { cx: shape.width as i32, cy: shape.height as i32 },
            };
            let bytes = std::slice::from_raw_parts((&raw const area).cast::<u8>(), size_of::<MFVideoArea>());
            t.SetBlob(&MF_MT_MINIMUM_DISPLAY_APERTURE, bytes)?;
            t.SetBlob(&MF_MT_GEOMETRIC_APERTURE, bytes)?;
        }
        let mut par = false;
        if let Some(input) = input {
            for key in [&MF_MT_FRAME_RATE, &MF_MT_PIXEL_ASPECT_RATIO] {
                if let Ok(v) = input.GetUINT64(key) {
                    t.SetUINT64(key, v)?;
                    par |= *key == MF_MT_PIXEL_ASPECT_RATIO;
                }
            }
            if let Ok(v) = input.GetUINT32(&MF_MT_VIDEO_ROTATION) {
                t.SetUINT32(&MF_MT_VIDEO_ROTATION, v)?;
            }
        }
        if !par {
            t.SetUINT64(&MF_MT_PIXEL_ASPECT_RATIO, (1 << 32) | 1)?;
        }
        t.SetUINT32(&MF_MT_VIDEO_PRIMARIES, color.primaries)?;
        t.SetUINT32(&MF_MT_TRANSFER_FUNCTION, color.transfer)?;
        if let Some(m) = color.matrix {
            t.SetUINT32(&MF_MT_YUV_MATRIX, m)?;
        }
        t.SetUINT32(&MF_MT_VIDEO_NOMINAL_RANGE, color.range)?;
        t.SetUINT32(&MF_MT_VIDEO_CHROMA_SITING, color.siting)?;
        if let Some(c) = color.custom_primaries {
            let custom = MT_CUSTOM_VIDEO_PRIMARIES {
                fRx: c[0],
                fRy: c[1],
                fGx: c[2],
                fGy: c[3],
                fBx: c[4],
                fBy: c[5],
                fWx: c[6],
                fWy: c[7],
            };
            let bytes =
                std::slice::from_raw_parts((&raw const custom).cast::<u8>(), size_of::<MT_CUSTOM_VIDEO_PRIMARIES>());
            t.SetBlob(&MF_MT_CUSTOM_VIDEO_PRIMARIES, bytes)?;
        }
        if let Some((cll, fall)) = color.content_light {
            t.SetUINT32(&MF_MT_MAX_LUMINANCE_LEVEL, cll)?;
            t.SetUINT32(&MF_MT_MAX_FRAME_AVERAGE_LUMINANCE_LEVEL, fall)?;
        }
        if let Some((max, min)) = color.mastering {
            t.SetUINT32(&MF_MT_MAX_MASTERING_LUMINANCE, max)?;
            t.SetUINT32(&MF_MT_MIN_MASTERING_LUMINANCE, min)?;
        }
        Ok(t)
    }
}

/// `f` (shown at `pts`) packed as `format` in a new sample of Media Foundation's.
fn sample_of(
    f: &GpuVideoFrame,
    pts: i64,
    format: OutFormat,
    duration: Option<i64>,
    discontinuity: bool,
) -> Result<IMFSample> {
    let VideoBuffer::Planes { data, planes } = &f.buffer else { return Err(MF_E_INVALID_STREAM_DATA.into()) };
    let layout = |i: usize| planes.get(i).map_or((0, 0), |p| (p.offset, p.stride));
    let (x, y, w, h) = f.visible;
    let src = Planes {
        data: (**data).as_ref(),
        planes: [layout(0), layout(1), layout(2)],
        format: f.format,
        visible: (x.max(0) as u32, y.max(0) as u32, w.max(1) as u32, h.max(1) as u32),
        limited: f.color.range == ColorRange::Limited,
    };
    let (fw, fh) = format.frame_size(src.visible.2, src.visible.3);
    let bytes = format.image_bytes(fw, fh);
    // SAFETY: a new buffer, written while locked (its `bytes`), in a new sample.
    unsafe {
        let buffer = MFCreateMemoryBuffer(bytes as u32)?;
        let mut p: *mut u8 = std::ptr::null_mut();
        let mut max = 0u32;
        buffer.Lock(&mut p, Some(&mut max), None)?;
        if p.is_null() || (max as usize) < bytes {
            let _ = buffer.Unlock();
            return Err(E_INVALIDARG.into());
        }
        pack::pack(&src, format, std::slice::from_raw_parts_mut(p, bytes));
        buffer.Unlock()?;
        buffer.SetCurrentLength(bytes as u32)?;
        let sample = MFCreateSample()?;
        sample.AddBuffer(&buffer)?;
        sample.SetSampleTime(pts)?;
        if let Some(d) = duration {
            sample.SetSampleDuration(d)?;
        }
        sample.SetUINT32(&MFSampleExtension_CleanPoint, 1)?;
        if discontinuity {
            sample.SetUINT32(&MFSampleExtension_Discontinuity, 1)?;
        }
        Ok(sample)
    }
}

impl IMFTransform_Impl for SoftwareDecoder_Impl {
    fn GetStreamLimits(&self, in_min: *mut u32, in_max: *mut u32, out_min: *mut u32, out_max: *mut u32) -> Result<()> {
        // SAFETY: the caller's out pointers.
        unsafe {
            for p in [in_min, in_max, out_min, out_max] {
                if !p.is_null() {
                    *p = 1;
                }
            }
        }
        Ok(())
    }

    fn GetStreamCount(&self, inputs: *mut u32, outputs: *mut u32) -> Result<()> {
        // SAFETY: the caller's out pointers.
        unsafe {
            for p in [inputs, outputs] {
                if !p.is_null() {
                    *p = 1;
                }
            }
        }
        Ok(())
    }

    fn GetStreamIDs(&self, _: u32, _: *mut u32, _: u32, _: *mut u32) -> Result<()> {
        // (fixed streams, numbered from 0: E_NOTIMPL is the answer the documentation asks for)
        Err(E_NOTIMPL.into())
    }

    fn GetInputStreamInfo(&self, id: u32, info: *mut MFT_INPUT_STREAM_INFO) -> Result<()> {
        stream(id)?;
        if !info.is_null() {
            // SAFETY: the caller's out pointer.
            unsafe {
                *info = MFT_INPUT_STREAM_INFO {
                    dwFlags: (MFT_INPUT_STREAM_WHOLE_SAMPLES.0 | MFT_INPUT_STREAM_SINGLE_SAMPLE_PER_BUFFER.0) as u32,
                    ..Default::default()
                }
            };
        }
        Ok(())
    }

    fn GetOutputStreamInfo(&self, id: u32) -> Result<MFT_OUTPUT_STREAM_INFO> {
        stream(id)?;
        let s = self.state();
        let size = match (s.shape, s.out_format) {
            (Some(shape), Some(f)) => {
                let (w, h) = f.frame_size(shape.width, shape.height);
                f.image_bytes(w, h) as u32
            }
            _ => 0,
        };
        // Samples of its own, one whole frame each.
        Ok(MFT_OUTPUT_STREAM_INFO {
            dwFlags: (MFT_OUTPUT_STREAM_PROVIDES_SAMPLES.0
                | MFT_OUTPUT_STREAM_WHOLE_SAMPLES.0
                | MFT_OUTPUT_STREAM_SINGLE_SAMPLE_PER_BUFFER.0
                | MFT_OUTPUT_STREAM_FIXED_SAMPLE_SIZE.0) as u32,
            cbSize: size,
            cbAlignment: 0,
        })
    }

    fn GetAttributes(&self) -> Result<IMFAttributes> {
        let mut s = self.state();
        if let Some(a) = &s.attributes {
            return Ok(a.clone());
        }
        // SAFETY: a new attribute store, its one attribute set.
        let attributes = unsafe {
            let mut a = None;
            MFCreateAttributes(&mut a, 1)?;
            let a = a.ok_or_else(|| Error::from(E_POINTER))?;
            // (its output type changes as the stream does: MF_E_TRANSFORM_STREAM_CHANGE)
            a.SetUINT32(&MFT_SUPPORT_DYNAMIC_FORMAT_CHANGE, 1)?;
            a
        };
        s.attributes = Some(attributes.clone());
        Ok(attributes)
    }

    fn GetInputStreamAttributes(&self, _: u32) -> Result<IMFAttributes> {
        Err(E_NOTIMPL.into())
    }

    fn GetOutputStreamAttributes(&self, _: u32) -> Result<IMFAttributes> {
        Err(E_NOTIMPL.into())
    }

    fn DeleteInputStream(&self, _: u32) -> Result<()> {
        Err(E_NOTIMPL.into())
    }

    fn AddInputStreams(&self, _: u32, _: *const u32) -> Result<()> {
        Err(E_NOTIMPL.into())
    }

    fn GetInputAvailableType(&self, id: u32, index: u32) -> Result<IMFMediaType> {
        stream(id)?;
        if index > 0 {
            return Err(MF_E_NO_MORE_TYPES.into());
        }
        // SAFETY: a new media type, its two GUIDs set.
        unsafe {
            let t = MFCreateMediaType()?;
            t.SetGUID(&MF_MT_MAJOR_TYPE, &MFMediaType_Video)?;
            t.SetGUID(&MF_MT_SUBTYPE, &subtype(self.codec))?;
            Ok(t)
        }
    }

    fn GetOutputAvailableType(&self, id: u32, index: u32) -> Result<IMFMediaType> {
        stream(id)?;
        let s = self.state();
        let Some(shape) = s.shape else { return Err(MF_E_TRANSFORM_TYPE_NOT_SET.into()) };
        let Some(&format) = shape.formats().get(index as usize) else { return Err(MF_E_NO_MORE_TYPES.into()) };
        output_type(&shape, format, s.input.as_ref())
    }

    fn SetInputType(&self, id: u32, t: Ref<IMFMediaType>, flags: u32) -> Result<()> {
        stream(id)?;
        let mut s = self.state();
        if !s.frames.is_empty() {
            return Err(MF_E_TRANSFORM_CANNOT_CHANGE_MEDIATYPE_WHILE_PROCESSING.into());
        }
        let Some(t) = t.as_ref() else {
            if flags & MFT_SET_TYPE_TEST_ONLY.0 as u32 == 0 {
                (s.input, s.decoder, s.shape, s.output, s.out_format) = (None, None, None, None, None);
            }
            return Ok(());
        };
        // SAFETY: getters of a live media type.
        let sub = unsafe {
            let video = t.GetGUID(&MF_MT_MAJOR_TYPE).is_ok_and(|g| g == MFMediaType_Video);
            t.GetGUID(&MF_MT_SUBTYPE).ok().filter(|_| video)
        };
        if sub != Some(subtype(self.codec)) && sub != Some(own_subtype(self.codec)) {
            return Err(MF_E_INVALIDMEDIATYPE.into());
        }
        // (stage 18) the session's own mode decides (and, under ON, whether Windows' decoders decode its stream
        // right); a type of no session's (a thumbnail's reader) is taken where an engine alive has ours decode
        // every stream of the codec
        let link = SessionLink::of_type(t);
        let taken = match &link {
            _ if sub == Some(own_subtype(self.codec)) => true,
            Some(l) => l.uses_ours(self.codec),
            None => codec_index(self.codec).is_some_and(|i| registry().every[i] > 0),
        };
        if !taken {
            return Err(MF_E_INVALIDMEDIATYPE.into());
        }
        if flags & MFT_SET_TYPE_TEST_ONLY.0 as u32 != 0 {
            return Ok(());
        }
        let ((w, h), hints) = input_facts(t);
        let decoder = SoftwareVideoDecoder::new(self.codec, &config_of(t), hints, 0).map_err(|why| {
            kompoz_platform_sys::system::log(&format!("kompoz: media: {:?}'s decoder: {why}", self.codec));
            Error::from(MF_E_INVALIDMEDIATYPE)
        })?;
        // (a guess until the first frame says: 8-bit 4:2:0, the container's colours)
        let color = hints
            .h273
            .map(|(p, tr, m)| VideoColor::from_h273(p, tr, m, false, h as i32))
            .unwrap_or_else(|| VideoColor::from_h273(2, 2, 2, false, h as i32));
        s.shape = Some(Shape { format: VideoPixelFormat::I420, rgb: false, width: w.max(2), height: h.max(2), color });
        s.input = Some(t.clone());
        s.decoder = Some(decoder);
        s.durations.clear();
        if let Some(link) = &link {
            link.taken.fetch_add(1, Ordering::Relaxed);
            link.own_video.store(true, Ordering::Release);
        }
        OPENED.fetch_add(1, Ordering::Relaxed);
        super::player::media_log(|| {
            format!(
                "KompozR's {:?} decoder takes a stream ({w}x{h}, session mode {:?})",
                self.codec,
                link.as_ref().map(|l| l.mode)
            )
        });
        s.link = link;
        Ok(())
    }

    fn SetOutputType(&self, id: u32, t: Ref<IMFMediaType>, flags: u32) -> Result<()> {
        stream(id)?;
        let mut s = self.state();
        let Some(t) = t.as_ref() else {
            if flags & MFT_SET_TYPE_TEST_ONLY.0 as u32 == 0 {
                (s.output, s.out_format) = (None, None);
            }
            return Ok(());
        };
        let Some(shape) = s.shape else { return Err(MF_E_TRANSFORM_TYPE_NOT_SET.into()) };
        // SAFETY: a getter of a live media type.
        let sub = unsafe { t.GetGUID(&MF_MT_SUBTYPE) }.map_err(|_| Error::from(MF_E_INVALIDMEDIATYPE))?;
        let Some(format) = shape.formats().into_iter().find(|f| out_subtype(*f) == sub) else {
            return Err(MF_E_INVALIDMEDIATYPE.into());
        };
        if flags & MFT_SET_TYPE_TEST_ONLY.0 as u32 != 0 {
            return Ok(());
        }
        s.output = Some(t.clone());
        s.out_format = Some(format);
        Ok(())
    }

    fn GetInputCurrentType(&self, id: u32) -> Result<IMFMediaType> {
        stream(id)?;
        self.state().input.clone().ok_or_else(|| MF_E_TRANSFORM_TYPE_NOT_SET.into())
    }

    fn GetOutputCurrentType(&self, id: u32) -> Result<IMFMediaType> {
        stream(id)?;
        self.state().output.clone().ok_or_else(|| MF_E_TRANSFORM_TYPE_NOT_SET.into())
    }

    fn GetInputStatus(&self, id: u32) -> Result<u32> {
        stream(id)?;
        Ok(if self.state().frames.is_empty() { MFT_INPUT_STATUS_ACCEPT_DATA.0 as u32 } else { 0 })
    }

    fn GetOutputStatus(&self) -> Result<u32> {
        Ok(if self.state().frames.is_empty() { 0 } else { MFT_OUTPUT_STATUS_SAMPLE_READY.0 as u32 })
    }

    fn SetOutputBounds(&self, _: i64, _: i64) -> Result<()> {
        Err(E_NOTIMPL.into())
    }

    fn ProcessEvent(&self, _: u32, _: Ref<IMFMediaEvent>) -> Result<()> {
        Err(E_NOTIMPL.into())
    }

    fn ProcessMessage(&self, message: MFT_MESSAGE_TYPE, _: usize) -> Result<()> {
        let mut s = self.state();
        match message {
            // A seek: what was taken in belongs to the media left behind.
            MFT_MESSAGE_COMMAND_FLUSH => {
                s.frames.clear();
                s.durations.clear();
                if let Some(link) = &s.link {
                    link.flushed();
                }
                if let Some(d) = &mut s.decoder {
                    d.reset();
                }
                s.discontinuity = true;
            }
            // The stream's end (or a format change ahead): what the decoder holds back, handed out next.
            MFT_MESSAGE_COMMAND_DRAIN => {
                let State { decoder, frames, .. } = &mut *s;
                if let Some(d) = decoder {
                    let mut out = Vec::new();
                    d.drain(&mut out);
                    frames.extend(out);
                }
            }
            // (software: no Direct3D device taken)
            MFT_MESSAGE_SET_D3D_MANAGER => return Err(E_NOTIMPL.into()),
            _ => {}
        }
        Ok(())
    }

    fn ProcessInput(&self, id: u32, sample: Ref<IMFSample>, _: u32) -> Result<()> {
        stream(id)?;
        let sample = sample.as_ref().ok_or_else(|| Error::from(E_POINTER))?;
        let mut s = self.state();
        if s.input.is_none() || s.decoder.is_none() {
            return Err(MF_E_TRANSFORM_TYPE_NOT_SET.into());
        }
        if !s.frames.is_empty() {
            return Err(MF_E_NOTACCEPTING.into());
        }
        // SAFETY: the sample's times and flags read; its one buffer (made contiguous) read while locked.
        unsafe {
            let time = sample.GetSampleTime().unwrap_or(0);
            if let Ok(d) = sample.GetSampleDuration() {
                if s.durations.len() >= 32 {
                    s.durations.pop_front();
                }
                s.durations.push_back((time, d));
            }
            if sample.GetUINT32(&MFSampleExtension_Discontinuity).is_ok_and(|v| v != 0) {
                s.discontinuity = true;
            }
            let buffer = sample.ConvertToContiguousBuffer()?;
            let mut p: *mut u8 = std::ptr::null_mut();
            let mut length = 0u32;
            buffer.Lock(&mut p, None, Some(&mut length))?;
            let data = if p.is_null() { &[][..] } else { std::slice::from_raw_parts(p, length as usize) };
            let mut out = Vec::new();
            // (stage 18) the HDR10+ beside the frame in its file, which the source dropped
            let beside = s.link.as_ref().and_then(|l| l.beside(time));
            let State { decoder, frames, .. } = &mut *s;
            let Some(decoder) = decoder else { return Err(MF_E_TRANSFORM_TYPE_NOT_SET.into()) };
            // (the time, in 100 ns units, carried through the decoder as it is)
            let decoded = decoder.decode_with(data, time, beside, &mut out);
            let _ = buffer.Unlock();
            frames.extend(out);
            if let Err(why) = decoded {
                // (frames before the first key frame a seek lands near are refused, not a damaged stream)
                if decoder.decoded() > 0 {
                    kompoz_platform_sys::system::log(&format!("kompoz: media: {:?}: {why}", self.codec));
                    return Err(MF_E_INVALID_STREAM_DATA.into());
                }
            }
        }
        Ok(())
    }

    fn ProcessOutput(&self, _: u32, count: u32, buffers: *mut MFT_OUTPUT_DATA_BUFFER, status: *mut u32) -> Result<()> {
        if count != 1 || buffers.is_null() {
            return Err(E_INVALIDARG.into());
        }
        if !status.is_null() {
            // SAFETY: the caller's out pointer.
            unsafe { *status = 0 };
        }
        // SAFETY: the caller's one output buffer.
        let out = unsafe { &mut *buffers };
        out.dwStatus = 0;
        let mut s = self.state();
        let Some(front) = s.frames.front() else { return Err(MF_E_TRANSFORM_NEED_MORE_INPUT.into()) };
        let shape = Shape::of(front);
        if s.shape != Some(shape) {
            // The frames are no longer what the output type says: the client asks for the types again.
            s.shape = Some(shape);
            (s.output, s.out_format) = (None, None);
            out.dwStatus = MFT_OUTPUT_DATA_BUFFER_FORMAT_CHANGE.0 as u32;
            return Err(MF_E_TRANSFORM_STREAM_CHANGE.into());
        }
        let Some(format) = s.out_format else { return Err(MF_E_TRANSFORM_TYPE_NOT_SET.into()) };
        let Some(frame) = s.frames.pop_front() else { return Err(MF_E_TRANSFORM_NEED_MORE_INPUT.into()) };
        let duration = s.durations.iter().find(|d| d.0 == frame.pts_us).map(|d| d.1);
        let discontinuity = std::mem::take(&mut s.discontinuity);
        let sample = sample_of(&frame.frame, frame.pts_us, format, duration, discontinuity)?;
        // (stage 18) the session shows the frame as decoded; else it is dropped here (its buffer back in the pool)
        if let Some(link) = &s.link {
            link.push(frame.pts_us, Arc::new(frame.frame));
        }
        out.pSample = std::mem::ManuallyDrop::new(Some(sample));
        if !s.frames.is_empty() {
            out.dwStatus = MFT_OUTPUT_DATA_BUFFER_INCOMPLETE.0 as u32;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A session's kept frames are taken by the time shown: the latest due with those before it, none before the
    /// first; a loop's start (kept after its end) for its own time, not its end's; each once.
    #[test]
    fn kept_frames_are_taken_by_their_time() {
        let link = SessionLink::new(ExtensionRendererMode::ON);
        let planes = || vec![kompoz_media_engine::PlaneLayout { offset: 0, stride: 2 }];
        let frame = |y: u8| {
            let color = kompoz_media_engine::VideoColor::BT709;
            Arc::new(GpuVideoFrame::from_planes(2, 2, VideoPixelFormat::Gray8, color, vec![y; 4], planes()))
        };
        let luma = |f: Option<Arc<GpuVideoFrame>>| match f.as_deref().map(|f| &f.buffer) {
            Some(kompoz_media_engine::VideoBuffer::Planes { data, .. }) => Some((**data).as_ref()[0]),
            _ => None,
        };
        for (time, y) in [(1_000_000, 1), (2_000_000, 2), (3_000_000, 3)] {
            link.push(time, frame(y));
        }
        assert_eq!(luma(link.frame_at(500_000)), None, "none due yet");
        assert_eq!(luma(link.frame_at(2_005_000)), Some(2), "the latest due, within a millisecond");
        assert_eq!(luma(link.frame_at(2_005_000)), None, "taken once");
        link.push(0, frame(10));
        link.push(1_000_000, frame(11));
        assert_eq!(luma(link.frame_at(3_000_000)), Some(3), "the loop's end, not its start");
        assert_eq!(luma(link.frame_at(0)), Some(10), "the loop's start");
        assert_eq!(luma(link.frame_at(1_000_000)), Some(11));
        // A flush (a loop's restart): what was kept shown only at its own time, let go of once a newer one is.
        link.push(8_000_000, frame(8));
        link.push(9_000_000, frame(9));
        link.flushed();
        link.push(0, frame(20));
        assert_eq!(luma(link.frame_at(9_000_000)), Some(9), "the loop's last frame, shown after the flush");
        assert_eq!(luma(link.frame_at(0)), Some(20));
        assert_eq!(luma(link.frame_at(8_000_000)), None, "let go of");
        link.push(5_000_000, frame(5));
        link.flushed();
        link.push(1_000_000, frame(21));
        assert_eq!(luma(link.frame_at(1_000_000)), Some(21), "a seek's frame, not one from before it");
        assert_eq!(luma(link.frame_at(5_000_000)), None, "let go of with it");
        assert!(!link.supplies_frames());
        link.set_tapping(true);
        assert!(link.supplies_frames());
    }

    /// The 64 × 48 VP9 stream's frames (a WebM made by the test: see the core's software_video tests), found by
    /// kompoz-media-engine's demuxer.
    fn vp9_frames() -> Option<Vec<(Vec<u8>, i64)>> {
        use kompoz_media_engine::software_video::demux::VideoDemuxer;
        use kompoz_media_engine::software_video::{CodedSource, SourceNext};
        let path = std::env::var_os("KOMPOZ_TEST_VP9_WEBM")?;
        let mut d = VideoDemuxer::open_file(std::path::Path::new(&path)).expect("KOMPOZ_TEST_VP9_WEBM opens");
        let mut frames = Vec::new();
        while let SourceNext::Frame(f) = d.next() {
            frames.push((f.data.to_vec(), f.pts_us * 10));
        }
        Some(frames)
    }

    fn sample(data: &[u8], time: i64) -> IMFSample {
        // SAFETY: a new buffer filled while locked, in a new sample.
        unsafe {
            let buffer = MFCreateMemoryBuffer(data.len() as u32).unwrap();
            let mut p: *mut u8 = std::ptr::null_mut();
            buffer.Lock(&mut p, None, None).unwrap();
            std::ptr::copy_nonoverlapping(data.as_ptr(), p, data.len());
            buffer.Unlock().unwrap();
            buffer.SetCurrentLength(data.len() as u32).unwrap();
            let s = MFCreateSample().unwrap();
            s.AddBuffer(&buffer).unwrap();
            s.SetSampleTime(time).unwrap();
            s.SetSampleDuration(333_333).unwrap();
            s
        }
    }

    /// The transform as a topology drives it: types, a stream change at the first frame, NV12 frames at their
    /// times, a flush; registered and found by `MFTEnumEx` (with `MFT_ENUM_FLAG_LOCALMFT`) first. The frames from
    /// `KOMPOZ_TEST_VP9_WEBM` (a 64 × 48 VP9 WebM) when it is set, else the transform's types and registration only.
    #[test]
    fn the_transform_decodes_as_a_topology_drives_it() {
        // SAFETY: Media Foundation started for the test; the transform called as a topology calls it.
        unsafe {
            MFStartup(MF_VERSION, MFSTARTUP_FULL).unwrap();
            let registration = Registration::new(ExtensionRendererMode::PREFER);
            assert!(registration.has(VideoCodec::Vp9));
            let input =
                MFT_REGISTER_TYPE_INFO { guidMajorType: MFMediaType_Video, guidSubtype: own_subtype(VideoCodec::Vp9) };
            let flags = MFT_ENUM_FLAG(MFT_ENUM_FLAG_ALL.0 | MFT_ENUM_FLAG_SORTANDFILTER.0);
            let (mut list, mut n): (*mut Option<IMFActivate>, u32) = (std::ptr::null_mut(), 0);
            MFTEnumEx(MFT_CATEGORY_VIDEO_DECODER, flags, Some(&input), None, &mut list, &mut n).unwrap();
            assert!(n >= 1, "ours is listed");
            let first = std::ptr::read(list).unwrap();
            for i in 1..n as usize {
                drop(std::ptr::read(list.add(i)));
            }
            CoTaskMemFree(Some(list as *const _));
            let t: IMFTransform = first.ActivateObject().unwrap();
            let in_type = MFCreateMediaType().unwrap();
            in_type.SetGUID(&MF_MT_MAJOR_TYPE, &MFMediaType_Video).unwrap();
            in_type.SetGUID(&MF_MT_SUBTYPE, &own_subtype(VideoCodec::Vp9)).unwrap();
            in_type.SetUINT64(&MF_MT_FRAME_SIZE, (64 << 32) | 48).unwrap();
            in_type.SetUINT64(&MF_MT_FRAME_RATE, (30 << 32) | 1).unwrap();
            t.SetInputType(0, &in_type, 0).expect("ours is the first listed: it takes VP9");
            let guess = t.GetOutputAvailableType(0, 0).unwrap();
            assert_eq!(guess.GetGUID(&MF_MT_SUBTYPE).unwrap(), MFVideoFormat_NV12);
            t.SetOutputType(0, &guess, 0).unwrap();
            let Some(frames) = vp9_frames() else { return };
            let mut times = Vec::new();
            // (each frame, then the end: VP9's frame-parallel decoder gives the last ones as it is drained)
            for input in frames.iter().map(Some).chain([None]) {
                match input {
                    Some((data, time)) => t.ProcessInput(0, &sample(data, *time), 0).unwrap(),
                    None => t.ProcessMessage(MFT_MESSAGE_COMMAND_DRAIN, 0).unwrap(),
                }
                loop {
                    let mut out = [MFT_OUTPUT_DATA_BUFFER::default()];
                    let mut status = 0;
                    match t.ProcessOutput(0, &mut out, &mut status) {
                        Ok(()) => {
                            let s = std::mem::ManuallyDrop::take(&mut out[0].pSample).unwrap();
                            assert_eq!(s.GetTotalLength().unwrap(), 64 * 48 * 3 / 2);
                            times.push(s.GetSampleTime().unwrap());
                        }
                        Err(e) if e.code() == MF_E_TRANSFORM_STREAM_CHANGE => {
                            let new = t.GetOutputAvailableType(0, 0).unwrap();
                            assert_eq!(new.GetUINT64(&MF_MT_FRAME_SIZE).unwrap(), (64 << 32) | 48);
                            assert_eq!(new.GetUINT64(&MF_MT_FRAME_RATE).unwrap(), (30 << 32) | 1);
                            t.SetOutputType(0, &new, 0).unwrap();
                        }
                        Err(e) => {
                            assert_eq!(e.code(), MF_E_TRANSFORM_NEED_MORE_INPUT);
                            break;
                        }
                    }
                }
            }
            assert!(!frames.is_empty());
            assert_eq!(times, frames.iter().map(|f| f.1).collect::<Vec<_>>(), "every frame at its time");
            t.ProcessMessage(MFT_MESSAGE_COMMAND_FLUSH, 0).unwrap();
            assert_eq!(t.GetOutputStatus().unwrap(), 0);
            drop(registration);
        }
    }

    /// Media Foundation's async callback, the result handed over.
    #[implement(IMFAsyncCallback)]
    struct Done(std::sync::mpsc::Sender<Carried<IMFAsyncResult>>);

    impl IMFAsyncCallback_Impl for Done_Impl {
        fn GetParameters(&self, _: *mut u32, _: *mut u32) -> Result<()> {
            Err(E_NOTIMPL.into())
        }

        fn Invoke(&self, result: Ref<IMFAsyncResult>) -> Result<()> {
            let _ = self.0.send(Carried(result.ok()?.clone()));
            Ok(())
        }
    }

    /// The video stream's type of a media source the session's extension made of `path` (as the media engine asks
    /// for it: the extension's begin and end).
    ///
    /// # Safety
    /// Media Foundation started.
    unsafe fn source_type(link: &SessionLink, path: &std::ffi::OsStr) -> (IMFMediaSource, IMFMediaType) {
        // (every type of every stream tagged: the current one checked)
        // SAFETY: the extension called as the media engine calls it; the source's descriptors read.
        unsafe {
            let extension = SessionExtension::of(link);
            let (tx, rx) = std::sync::mpsc::channel();
            let callback: IMFAsyncCallback = Done(tx).into();
            let url = ::windows_core::BSTR::from(std::path::Path::new(path).display().to_string());
            let mut cookie = None;
            extension.BeginCreateObject(&url, None, MF_OBJECT_MEDIASOURCE, &mut cookie, &callback, None).unwrap();
            let result =
                rx.recv_timeout(std::time::Duration::from_secs(20)).expect("the extension answers").into_inner();
            let source: IMFMediaSource = extension.EndCreateObject(&result).expect("a media source").cast().unwrap();
            let pd = source.CreatePresentationDescriptor().unwrap();
            let (mut selected, mut sd) = (BOOL(0), None);
            pd.GetStreamDescriptorByIndex(0, &mut selected, &mut sd).unwrap();
            let t = sd.unwrap().GetMediaTypeHandler().unwrap().GetCurrentMediaType().unwrap();
            (source, t)
        }
    }

    /// Our transform of `codec` (its subtype), as the topology finds it first for our subtype of it.
    ///
    /// # Safety
    /// Media Foundation started, ours registered for the codec.
    unsafe fn our_transform(codec: GUID) -> IMFTransform {
        let ours = CODECS.into_iter().find(|&c| subtype(c) == codec).map_or(codec, own_subtype);
        // SAFETY: the enumeration's array read, each released, the array freed.
        unsafe {
            let input = MFT_REGISTER_TYPE_INFO { guidMajorType: MFMediaType_Video, guidSubtype: ours };
            let flags = MFT_ENUM_FLAG(MFT_ENUM_FLAG_ALL.0 | MFT_ENUM_FLAG_SORTANDFILTER.0);
            let (mut list, mut n): (*mut Option<IMFActivate>, u32) = (std::ptr::null_mut(), 0);
            MFTEnumEx(MFT_CATEGORY_VIDEO_DECODER, flags, Some(&input), None, &mut list, &mut n).unwrap();
            assert!(n >= 1, "ours is listed");
            let first = std::ptr::read(list).unwrap();
            for i in 1..n as usize {
                drop(std::ptr::read(list.add(i)));
            }
            CoTaskMemFree(Some(list as *const _));
            first.ActivateObject().unwrap()
        }
    }

    /// (stage 18) Two players at once, one preferring KompozR's decoders and one never using them (each engine's
    /// registration alive): each session's source is made by its extension, its types naming it, and our transform
    /// takes the preferring session's VP9 and refuses the other's (the topology then takes the next decoder); the
    /// preferring session gets each frame as decoded, by its time.
    #[test]
    fn two_players_in_different_modes_each_get_their_own() {
        let Some(path) = std::env::var_os("KOMPOZ_TEST_VP9_WEBM") else { return };
        // SAFETY: Media Foundation started for the test; the transforms called as a topology calls them.
        unsafe {
            MFStartup(MF_VERSION, MFSTARTUP_FULL).unwrap();
            let (prefer_engine, off_engine) =
                (Registration::new(ExtensionRendererMode::PREFER), Registration::new(ExtensionRendererMode::OFF));
            let prefer = SessionLink::new(ExtensionRendererMode::PREFER);
            let off = SessionLink::new(ExtensionRendererMode::OFF);
            let on = SessionLink::new(ExtensionRendererMode::ON);
            // (Windows' WebM source hands VP9 as it is; wine's decodes it itself, its types raw: the type the
            // topology would give a decoder is made as Windows' source makes it, the source's tag copied)
            let vp9_of = |link: &SessionLink| {
                let (source, t) = source_type(link, &path);
                let token = t.GetUINT64(&KOMPOZ_SESSION).expect("the source's type names its session");
                assert_eq!(token, link.token);
                let vp9 = MFCreateMediaType().unwrap();
                vp9.SetGUID(&MF_MT_MAJOR_TYPE, &MFMediaType_Video).unwrap();
                vp9.SetGUID(&MF_MT_SUBTYPE, &MFVideoFormat_VP90).unwrap();
                vp9.SetUINT64(&MF_MT_FRAME_SIZE, (64 << 32) | 48).unwrap();
                vp9.SetUINT64(&MF_MT_FRAME_RATE, (30 << 32) | 1).unwrap();
                vp9.SetUINT64(&KOMPOZ_SESSION, token).unwrap();
                let _ = source.Shutdown();
                vp9
            };
            let (prefer_type, off_type, on_type) = (vp9_of(&prefer), vp9_of(&off), vp9_of(&on));
            let t = our_transform(MFVideoFormat_VP90);
            let refused = t.SetInputType(0, &off_type, 0).expect_err("OFF's session: never ours");
            assert_eq!(refused.code(), MF_E_INVALIDMEDIATYPE);
            assert_eq!(
                t.SetInputType(0, &on_type, MFT_SET_TYPE_TEST_ONLY.0 as u32).is_ok(),
                !system_decoder(VideoCodec::Vp9),
                "ON's session: ours only without Windows' own"
            );
            on.set_windows_decodes(false);
            assert!(
                t.SetInputType(0, &on_type, MFT_SET_TYPE_TEST_ONLY.0 as u32).is_ok(),
                "ON's session of a stream Windows' decoders don't decode right (4:4:4, 12 bits...): ours"
            );
            t.SetInputType(0, &prefer_type, 0).expect("PREFER's session: ours");
            assert_eq!((prefer.taken.load(Ordering::Relaxed), off.taken.load(Ordering::Relaxed)), (1, 0));
            // (an untagged type, a thumbnail's reader: taken while registered)
            let plain = MFCreateMediaType().unwrap();
            prefer_type.CopyAllItems(&plain).unwrap();
            plain.DeleteItem(&KOMPOZ_SESSION).unwrap();
            our_transform(MFVideoFormat_VP90).SetInputType(0, &plain, MFT_SET_TYPE_TEST_ONLY.0 as u32).unwrap();
            // The preferring session's frames, decoded: handed to it by their time, its colours as the decoder says.
            let guess = t.GetOutputAvailableType(0, 0).unwrap();
            t.SetOutputType(0, &guess, 0).unwrap();
            let frames = vp9_frames().unwrap();
            let mut times = Vec::new();
            for (data, time) in &frames {
                t.ProcessInput(0, &sample(data, *time), 0).unwrap();
                loop {
                    let mut out = [MFT_OUTPUT_DATA_BUFFER::default()];
                    let mut status = 0;
                    match t.ProcessOutput(0, &mut out, &mut status) {
                        Ok(()) => {
                            let s = std::mem::ManuallyDrop::take(&mut out[0].pSample).unwrap();
                            times.push(s.GetSampleTime().unwrap());
                        }
                        Err(e) if e.code() == MF_E_TRANSFORM_STREAM_CHANGE => {
                            t.SetOutputType(0, &t.GetOutputAvailableType(0, 0).unwrap(), 0).unwrap();
                        }
                        Err(_) => break,
                    }
                }
            }
            assert!(times.len() >= 3, "{times:?}");
            let last = *times.last().unwrap();
            let shown =
                prefer.frame_at(times[times.len() - 3]).expect("a recent frame, as decoded (the last few kept)");
            assert_eq!((shown.width, shown.height, shown.format), (64, 48, VideoPixelFormat::I420));
            assert!(matches!(shown.buffer, VideoBuffer::Planes { .. }));
            let latest = prefer.frame_at(last).expect("the last frame");
            assert!(prefer.frame_at(last).is_none(), "each frame handed over once");
            assert_eq!(latest.width, 64);
            assert!(off.frame_at(last).is_none());
            drop((prefer_engine, off_engine));
        }
    }

    /// An IVF file's frames.
    fn ivf_frames(bytes: &[u8]) -> Vec<Vec<u8>> {
        let (mut frames, mut at) = (Vec::new(), 32);
        while at + 12 <= bytes.len() {
            let size = u32::from_le_bytes(bytes[at..at + 4].try_into().unwrap()) as usize;
            frames.push(bytes[at + 12..at + 12 + size].to_vec());
            at += 12 + size;
        }
        frames
    }

    /// `units` (`codec`'s frames — AV1 temporal units —, 100 ms apart) through our transform for a session preferring ours: the frames
    /// the session gets, as decoded.
    ///
    /// # Safety
    /// Media Foundation started, ours registered for AV1.
    unsafe fn session_frames(codec: GUID, units: &[Vec<u8>]) -> Vec<Arc<GpuVideoFrame>> {
        // SAFETY: as session_frames_of's.
        unsafe { session_frames_of(codec, units, None) }
    }

    /// [`session_frames`] for a session whose file's container says `color`.
    ///
    /// # Safety
    /// As session_frames'.
    unsafe fn session_frames_of(
        codec: GUID,
        units: &[Vec<u8>],
        color: Option<crate::color::MediaColor>,
    ) -> Vec<Arc<GpuVideoFrame>> {
        // SAFETY: the transform called as a topology calls it.
        unsafe {
            let link = SessionLink::new(ExtensionRendererMode::PREFER);
            if let Some(color) = color {
                link.set_color(color);
            }
            let t = our_transform(codec);
            let in_type = MFCreateMediaType().unwrap();
            in_type.SetGUID(&MF_MT_MAJOR_TYPE, &MFMediaType_Video).unwrap();
            in_type.SetGUID(&MF_MT_SUBTYPE, &codec).unwrap();
            in_type.SetUINT64(&MF_MT_FRAME_SIZE, (64 << 32) | 48).unwrap();
            in_type.SetUINT64(&KOMPOZ_SESSION, link.token).unwrap();
            t.SetInputType(0, &in_type, 0).unwrap();
            t.SetOutputType(0, &t.GetOutputAvailableType(0, 0).unwrap(), 0).unwrap();
            let mut shown = Vec::new();
            let mut take = |t: &IMFTransform| loop {
                let mut out = [MFT_OUTPUT_DATA_BUFFER::default()];
                let mut status = 0;
                match t.ProcessOutput(0, &mut out, &mut status) {
                    Ok(()) => {
                        let s = std::mem::ManuallyDrop::take(&mut out[0].pSample).unwrap();
                        let time = s.GetSampleTime().unwrap();
                        shown.push(link.frame_at(time).expect("the session gets the frame"));
                    }
                    Err(e) if e.code() == MF_E_TRANSFORM_STREAM_CHANGE => {
                        t.SetOutputType(0, &t.GetOutputAvailableType(0, 0).unwrap(), 0).unwrap();
                    }
                    Err(_) => break,
                }
            };
            for (i, unit) in units.iter().enumerate() {
                t.ProcessInput(0, &sample(unit, i as i64 * 1_000_000), 0).unwrap();
                take(&t);
            }
            t.ProcessMessage(MFT_MESSAGE_COMMAND_DRAIN, 0).unwrap();
            take(&t);
            shown
        }
    }

    /// (stage 18) VP9's HDR10+ in WebM's BlockAdditional, which Media Foundation's sources drop, reaches each frame
    /// from KompozR's container index of the session's file — every frame its own (frame 3 none), SDR frames too.
    #[test]
    fn webm_hdr10_plus_reaches_each_frame_beside_media_foundation_s_source() {
        use kompoz_video::dynamic::craft::hdr10plus_payload;
        let Some(dir) = std::env::var_os("KOMPOZ_TEST_MF_DIR") else { return };
        let units = ivf_frames(&std::fs::read(std::path::Path::new(&dir).join("yuv440.ivf")).unwrap());
        let ebml = |id: u32, body: &[u8]| {
            let mut out: Vec<u8> = id.to_be_bytes().into_iter().skip_while(|&b| b == 0).collect();
            out.push(0x01);
            out.extend(&(body.len() as u64).to_be_bytes()[1..]);
            out.extend_from_slice(body);
            out
        };
        let peak = |i: usize| match i {
            3 => None,
            _ if i < 3 => Some(800.0),
            _ => Some(400.0),
        };
        let mut cluster = ebml(0xE7, &[0]);
        for (i, unit) in units.iter().enumerate() {
            let mut block = vec![0x81];
            block.extend((i as i16 * 100).to_be_bytes());
            block.push(0);
            block.extend_from_slice(unit);
            let mut group = ebml(0xA1, &block);
            if let Some(p) = peak(i) {
                let t35 = hdr10plus_payload(if p > 500.0 { [8000, 6000, 4000] } else { [4000, 3000, 2000] });
                group.extend(ebml(0x75A1, &ebml(0xA6, &[ebml(0xEE, &[4]), ebml(0xA5, &t35)].concat())));
            }
            cluster.extend(ebml(0xA0, &group));
        }
        let entry = [ebml(0xD7, &[1]), ebml(0x83, &[1]), ebml(0x86, b"V_VP9")].concat();
        let info = ebml(0x1549_A966, &ebml(0x2A_D7B1, &1_000_000u32.to_be_bytes()));
        let segment = [info, ebml(0x1654_AE6B, &ebml(0xAE, &entry)), ebml(0x1F43_B675, &cluster)].concat();
        let file = [ebml(0x1A45_DFA3, &ebml(0x4282, b"webm")), ebml(0x1853_8067, &segment)].concat();
        let path = std::env::temp_dir().join(format!("kompoz-mf-additions-{}.webm", std::process::id()));
        std::fs::write(&path, file).unwrap();
        let color = crate::color::MediaColor::of_uri(&path.display().to_string(), false, |_| true);
        assert!(color.container.hdr10plus, "the probe finds it");
        // SAFETY: Media Foundation started for the test.
        unsafe {
            MFStartup(MF_VERSION, MFSTARTUP_FULL).unwrap();
            let registration = Registration::new(ExtensionRendererMode::PREFER);
            let frames = session_frames_of(MFVideoFormat_VP90, &units, Some(color));
            assert_eq!(frames.len(), units.len(), "every frame");
            for (i, f) in frames.iter().enumerate() {
                assert_eq!(f.dynamic_hdr.map(|d| d.scene_peak_nits), peak(i), "frame {i}");
            }
            drop(registration);
        }
        let _ = std::fs::remove_file(&path);
    }

    /// (stage 18) A session's frames from KompozR's decoders keep their own colours where Media Foundation has no
    /// name for them (its video processor's conversion would have only BT.601/709/2020 and its known curves), their
    /// layout as decoded (4:4:4, 10 bits: no conversion to what Media Foundation's formats hold), and each frame's
    /// dynamic HDR metadata (AV1 HDR10+ T.35 messages: frames 0-4 800 cd/m², 5-9 400). The streams are FFmpeg's
    /// (`KOMPOZ_TEST_MF_DIR`: ycgco.ivf, ictcp.ivf, 240m-film-1361.ivf, av1-plain.ivf — see engfix's notes for the
    /// commands).
    #[test]
    fn a_session_gets_its_frames_with_their_own_colours_and_dynamic_metadata() {
        use kompoz_media_engine::{ColorPrimaries as P, ColorTransfer as T, SdrCurve, YCbCrMatrix as M};
        let Some(dir) = std::env::var_os("KOMPOZ_TEST_MF_DIR") else { return };
        let dir = std::path::PathBuf::from(dir);
        // SAFETY: Media Foundation started for the test.
        unsafe {
            MFStartup(MF_VERSION, MFSTARTUP_FULL).unwrap();
            let registration = Registration::new(ExtensionRendererMode::PREFER);
            let (av1, vp9) = (MFVideoFormat_AV1, MFVideoFormat_VP90);
            let cases = [
                ("ycgco", av1, M::YCgCo, P::Bt709, T::Sdr, VideoPixelFormat::I444),
                ("ictcp", av1, M::ICtCp, P::Bt2020, T::Pq, VideoPixelFormat::I010),
                ("240m-film-1361", av1, M::Smpte240, P::Film, T::Curve(SdrCurve::Bt1361), VideoPixelFormat::I420),
                // (12-bit RGB: Media Foundation's RGB formats hold 10 bits; 4:4:0: none of its formats)
                ("gbr12", av1, M::Identity, P::Bt709, T::Curve(SdrCurve::Srgb), VideoPixelFormat::I412),
                ("yuv440", vp9, M::Bt601, P::Bt709, T::Sdr, VideoPixelFormat::I440),
            ];
            for (name, codec, matrix, primaries, transfer, format) in cases {
                let units = ivf_frames(&std::fs::read(dir.join(format!("{name}.ivf"))).unwrap());
                let frames = session_frames(codec, &units);
                assert_eq!(frames.len(), units.len(), "{name}: every frame");
                let f = &frames[0];
                let c = f.color;
                println!("{name}: {c:?} {:?}", f.format);
                assert_eq!(f.format, format, "{name}");
                if name != "yuv440" {
                    assert_eq!((c.matrix, c.primaries, c.transfer), (matrix, primaries, transfer), "{name}");
                }
                if name == "gbr12" {
                    // (every 12-bit code as coded: G 1000, B 2050, R 3000 in the planes' order)
                    let VideoBuffer::Planes { data, planes } = &f.buffer else { panic!("planes") };
                    let code = |i: usize| {
                        let at = planes[i].offset + 24 * planes[i].stride + 32 * 2;
                        let data = (**data).as_ref();
                        u16::from_le_bytes([data[at], data[at + 1]])
                    };
                    assert_eq!([code(0), code(1), code(2)], [1000, 2050, 3000]);
                }
            }
            // HDR10+ in the temporal units (a metadata OBU after the temporal delimiter), the stream tagged SDR.
            use kompoz_video::dynamic::craft::hdr10plus_payload;
            let plain = ivf_frames(&std::fs::read(dir.join("av1-plain.ivf")).unwrap());
            let crafted: Vec<Vec<u8>> = plain
                .iter()
                .enumerate()
                .map(|(i, tu)| {
                    let t35 = hdr10plus_payload(if i < 5 { [8000, 6000, 4000] } else { [4000, 3000, 2000] });
                    let mut obu = vec![(5 << 3) | 2, (t35.len() + 2) as u8, 4];
                    obu.extend_from_slice(&t35);
                    obu.push(0x80);
                    [&tu[..2], &obu[..], &tu[2..]].concat()
                })
                .collect();
            let frames = session_frames(av1, &crafted);
            let peaks: Vec<_> = frames.iter().map(|f| f.dynamic_hdr.map(|d| d.scene_peak_nits)).collect();
            assert_eq!(peaks.len(), 10);
            assert!(peaks[..5].iter().all(|p| *p == Some(800.0)), "{peaks:?}");
            assert!(peaks[5..].iter().all(|p| *p == Some(400.0)), "{peaks:?}");
            drop(registration);
        }
    }
}
