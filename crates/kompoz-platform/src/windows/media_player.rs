//! The media player's engine on Windows (kompoz-media-engine's `PlaybackEngine`): Media Foundation's media engine
//! (`IMFMediaEngine`) in frame-server mode, one per session — Nucleus's Windows engine (`mediaplayer_windows.cpp`)
//! in Rust, through the `windows` crate's bindings.
//!
//! Each session has a render thread of its own. It polls the engine every 4 ms while something may change (50 ms
//! once a paused player has been idle a second; a command wakes it at once): the position (cached, so a getter never
//! waits on the engine), a seek that never said it landed, the seek queued behind the one in flight (the engine drops
//! one issued mid-seek), a paused seek whose frame never came (issued again through a detour: an adaptive source
//! sometimes never hands a paused engine its frame), a live stream's seekable window, the subtitle cues showing, and
//! the frames: when the engine has a new one (`OnVideoStreamTick`), `TransferVideoFrame` writes it into a Direct3D 11
//! texture of the session's (the engine decodes on the GPU through a DXGI device manager: hardware, else WARP) — RGBA,
//! or half floats in scRGB for HDR media where nothing better is had (its range kept: 1.0 is 80 cd/m²) —, a ring of
//! them shared (NT handles) where the renderer's Vulkan device is on the same adapter and imports them (stage 17 V7):
//! the frame handed to the session's [`VideoOutput`] is the texture itself, written and waited for, sampled where it
//! is, and the texture is written again only once the renderer let go of it. Where the renderer can't import it
//! (another adapter, a software Vulkan), the texture is read back into memory (the renderer uploads it). Frames are
//! turned by the renderer as the stream's rotation says. (stage 18) HDR media's frames (PQ, HLG) are the decoder's own
//! instead: a video effect of ours in the engine ([`super::media_video_tap`]) keeps each as decoded (P010 / P016), and
//! the session shows it by its time — the engine's conversion tone maps HDR to the display Windows shows, and only
//! KompozR's renderer should.
//!
//! The engine's own events (`IMFMediaEngineNotify`, on Media Foundation's worker threads) only read and report:
//! every engine command runs under the session's lock, from the UI thread or the render thread, never inside a
//! notification. Every report goes through the listener while the session's report lock is held and the session
//! isn't released; `release` sets that under the lock, stops the render thread and shuts the engine down, so nothing
//! is reported once it returns.
//!
//! Pitfalls of the engine handled here (C++ Kompoz's notes and Nucleus's): `Play()` puts the rate back to the
//! default one, so both the default and the current rate are set; the engine loops by seeking back to 0, a seek none
//! of ours asked for (reported as a loop); some sources never answer a seek with SEEKED (a seek the engine is no
//! longer working on is over); the engine's approximate seek mode lands where it was asked, not on a key frame, so a
//! seek to the closest key frame finds that key frame itself (a source reader's compressed samples, read by the
//! render thread) and seeks there exactly — approximately only where no key frame can be found.
//!
//! Tracks: the picture (one video track: the engine adapts an adaptive stream's variants by itself), the audio
//! streams ("a:<stream>"), and the media's own subtitle tracks ("t:<n>": Matroska's SubRip, SSA and WebVTT, MP4's
//! timed text and WebVTT), read from the container by [`crate::media_text`] on a thread of the session's own — the
//! tracks at once, the cues once a text track is chosen — and reported as the position reaches them: Media
//! Foundation's sources don't list subtitle streams (its media engine's IMFTimedText proved unreliable to Nucleus).
//! The same read gives the audio tracks' names and the file's default one: Media Foundation's MPEG-4 source reads a
//! name one character too long and starts the last audio track, so the default (else the first) is the stream
//! wanted from the start, and the names are the container's. An audio stream asked for is switched to as playback
//! starts, or while playing once the asks settle (see `audio_wanted`).
//! HTTP headers go through a loopback proxy ([`super::media_proxy`]): Media Foundation's network source sends none
//! of an app's. Thumbnails come from a source reader of their own.
//!
//! The audio goes through an effect of ours ([`super::media_effect`], inserted in every engine as Nucleus's is): the
//! loudness, the equalizer and the output level, and the silences watched as the engine decodes ahead of what is
//! heard — the render thread then seeks over a silence playback is in when `skipSilence` is on (a seek of its own,
//! not reported: Media Foundation has no such setting), or plays it 4× faster where none is known ahead.
//!
//! What this engine leaves out: the pitch kept or not at another speed (the engine decides), gapless playlists (the
//! engine plays one source: the player swaps in the next one's session at the end) and timed metadata (the engine
//! reports none).
//!
//! The only `unsafe` code of the engine is here, each block saying why it holds.

#![allow(unsafe_code)]

use super::media_decoder::{self, Registration, SessionExtension, SessionLink};
use super::media_decoder_pack;
use super::media_effect::AudioEffect;
use super::media_proxy;
use super::media_sound_decoder::{self, SoundRegistration};
use super::media_video_tap::{self, VideoFacts, VideoTap};
use crate::media_text;
use ::windows::Win32::Foundation::{
    ERROR_ACCESS_DENIED, ERROR_FILE_NOT_FOUND, ERROR_INVALID_NAME, ERROR_PATH_NOT_FOUND, HMODULE, RECT,
};
use ::windows::Win32::Graphics::Direct3D::{
    D3D_DRIVER_TYPE_HARDWARE, D3D_DRIVER_TYPE_WARP, D3D_FEATURE_LEVEL, D3D_FEATURE_LEVEL_10_0, D3D_FEATURE_LEVEL_10_1,
    D3D_FEATURE_LEVEL_11_0, D3D_FEATURE_LEVEL_11_1,
};
use ::windows::Win32::Graphics::Direct3D11::{
    D3D11_BIND_RENDER_TARGET, D3D11_BIND_SHADER_RESOURCE, D3D11_CPU_ACCESS_READ, D3D11_CREATE_DEVICE_BGRA_SUPPORT,
    D3D11_CREATE_DEVICE_VIDEO_SUPPORT, D3D11_MAP_READ, D3D11_MAPPED_SUBRESOURCE, D3D11_QUERY_DESC, D3D11_QUERY_EVENT,
    D3D11_RESOURCE_MISC_SHARED, D3D11_RESOURCE_MISC_SHARED_NTHANDLE, D3D11_SDK_VERSION, D3D11_TEXTURE2D_DESC,
    D3D11_USAGE_DEFAULT, D3D11_USAGE_STAGING, D3D11CreateDevice, ID3D11Device, ID3D11DeviceContext, ID3D11Multithread,
    ID3D11Query, ID3D11Texture2D,
};
use ::windows::Win32::Graphics::DirectComposition::{IDCompositionDesktopDevice, IDCompositionVisual2};
use ::windows::Win32::Graphics::Dxgi::Common::{
    DXGI_FORMAT_B8G8R8A8_UNORM, DXGI_FORMAT_R8G8B8A8_UNORM, DXGI_FORMAT_R16G16B16A16_FLOAT, DXGI_SAMPLE_DESC,
};
use ::windows::Win32::Graphics::Dxgi::{
    DXGI_PRESENT, DXGI_SCALING_STRETCH, DXGI_SWAP_CHAIN_DESC1, DXGI_SWAP_CHAIN_FLAG, DXGI_SWAP_EFFECT_FLIP_SEQUENTIAL,
    DXGI_USAGE_RENDER_TARGET_OUTPUT, IDXGIFactory2, IDXGISwapChain1,
};
use ::windows::Win32::Graphics::Dxgi::{
    DXGI_SHARED_RESOURCE_READ, DXGI_SHARED_RESOURCE_WRITE, IDXGIDevice, IDXGIResource1, IDXGISwapChain3,
};
use ::windows::Win32::Media::MediaFoundation::*;
use ::windows::Win32::System::Com::StructuredStorage::{PROPVARIANT, PropVariantClear};
use ::windows::Win32::System::Com::{CLSCTX_INPROC_SERVER, CoCreateInstance, CoIncrementMTAUsage};
use ::windows::Win32::System::Variant::{VT_CLSID, VT_I8, VT_LPWSTR, VT_UI4, VT_UI8};
use ::windows_core::{BSTR, GUID, HRESULT, Interface, implement};
use kompoz_gpu::device::{ExternalTarget, Format as GpuFormat};
use kompoz_gpu::video_layer::{LayerDraw, VideoLayerRenderer};
use kompoz_gpu::{HdrEncoding, VideoTarget};
use kompoz_media_engine::audio::{AudioEffects, SKIP_FAST_RATE, SilenceSkipper};
use kompoz_media_engine::engine::{
    EngineConfig, FailedSession, FrameDecoder, MediaInfo, PlaybackEngine, PlaybackSession, SessionErrorKind,
    SessionListener, UnavailableEngine, VideoFrame, VideoOutput, set_media_http_client, set_playback_engine_factory,
};
use kompoz_media_engine::software_video::SoftwareEngine;
use kompoz_media_engine::{
    ColorPrimaries, ColorRange, ColorTransfer, GpuVideoFrame, HdrMetadata, PlaneLayout, VideoBuffer, VideoColor,
    VideoPixelFormat,
};
use kompoz_media_engine::{EqualizerBand, ExtensionRendererMode, MediaTrack, PlaybackStats, SeekMode, TrackType};
use std::collections::BTreeMap;
use std::ops::RangeInclusive;
use std::rc::Rc;
use std::sync::atomic::{AtomicBool, AtomicI64, AtomicU32, Ordering};
use std::sync::{Arc, Condvar, Mutex, MutexGuard, OnceLock, Weak};
use std::time::{Duration, Instant};

// ---- Timing (Nucleus's) ----

/// A seek the engine stopped working on this long ago is over, SEEKED or not.
const SEEK_SETTLE: Duration = Duration::from_millis(250);
/// A paused seek that landed without its frame is issued again after this long, at most this often.
const SEEK_FRAME_RETRY: Duration = Duration::from_millis(300);
const SEEK_FRAME_RETRIES: u32 = 3;
/// The frame containing a target starts at most one frame before it (4 fps and up).
const SEEK_FRAME_TOLERANCE_MS: i64 = 250;
const SEEK_DETOUR_MS: i64 = 1_000;
/// How many compressed samples a key-frame search reads at most (a longer GOP lands on the key frame before).
const KEY_FRAME_SEARCH: usize = 1000;
/// How long the audio stream asked for stays the same before the playing engine is switched to it.
const AUDIO_SETTLE: Duration = Duration::from_millis(100);
const TICK: Duration = Duration::from_millis(4);
const IDLE_TICK: Duration = Duration::from_millis(50);
const ACTIVE: Duration = Duration::from_secs(1);

pub(super) fn media_log(what: impl FnOnce() -> String) {
    static ON: OnceLock<bool> = OnceLock::new();
    if *ON.get_or_init(|| std::env::var_os("KOMPOZ_MEDIA_TRACE").is_some_and(|v| v == "1")) {
        crate::system::log(&format!("kompoz: media: {}", what()));
    }
}

// ---- Media Foundation, started once ----

/// Media Foundation started (and every thread without COM of its own in the process's multithreaded apartment: the
/// engine's callbacks, the render and reader threads, a test's main thread), or why not.
pub(super) fn media_foundation() -> Result<(), &'static str> {
    static STARTED: OnceLock<Result<(), String>> = OnceLock::new();
    let started = STARTED.get_or_init(|| {
        // SAFETY: plain calls; the MTA's usage cookie is kept for the process's life (never decremented).
        unsafe {
            CoIncrementMTAUsage().map_err(|e| format!("no COM ({e})"))?;
            MFStartup(MF_VERSION, MFSTARTUP_FULL).map_err(|e| format!("Media Foundation didn't start ({e})"))
        }
    });
    match started {
        Ok(()) => Ok(()),
        Err(why) => {
            static TOLD: AtomicBool = AtomicBool::new(false);
            if !TOLD.swap(true, Ordering::Relaxed) {
                crate::system::log(&format!("kompoz: media: {why}: players can't play"));
            }
            Err(why)
        }
    }
}

/// (stage 18) How many times KompozR's video decoder transform (AV1, VP9, VP8) took a stream to decode in this
/// process: which decoder played, for tests and diagnostics (as Linux's `kompoz_decoders_opened`).
pub fn kompoz_decoders_opened() -> u64 {
    media_decoder::OPENED.load(Ordering::Relaxed)
}

/// (stage 18) How many times KompozR's sound decoder transform (Opus, Vorbis, FLAC, MPEG audio) took a stream to
/// decode in this process.
pub fn kompoz_sound_decoders_opened() -> u64 {
    super::media_sound_decoder::OPENED.load(Ordering::Relaxed)
}

/// (stage 18) How many media were handed to KompozR's own engine (`SoftwareEngine`: IVF; Ogg where Media
/// Foundation reads no such file, and an Ogg's Theora KompozR's decoder decodes in the player's mode) in this process,
/// its own decoders playing all of them.
pub fn kompoz_engines_opened() -> u64 {
    OWN_ENGINES.load(Ordering::Relaxed)
}

static OWN_ENGINES: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

/// Whether Media Foundation's media engine can be made here (Windows N without its Media Feature Pack, a server
/// without Media Foundation installed: no).
pub fn media_foundation_available() -> bool {
    media_foundation().is_ok()
        // SAFETY: a plain creation, released at once.
        && unsafe {
            CoCreateInstance::<_, IMFMediaEngineClassFactory>(&CLSID_MFMediaEngineClassFactory, None, CLSCTX_INPROC_SERVER)
        }
        .is_ok()
}

// ---- The Direct3D 11 device every session shares ----

struct Device {
    device: ID3D11Device,
    context: ID3D11DeviceContext,
    manager: IMFDXGIDeviceManager,
    /// Its adapter's LUID (what tells whether the renderer's Vulkan device is on the same GPU: frames shared).
    luid: Option<[u8; 8]>,
}

// SAFETY: the device is made multithread-protected (its immediate context locks around each call) and the DXGI device
// manager is free-threaded: both are used from the engine's threads and each session's render thread.
unsafe impl Send for Device {}
// SAFETY: as above.
unsafe impl Sync for Device {}

fn acquire_device() -> Result<Arc<Device>, String> {
    static DEVICE: Mutex<Weak<Device>> = Mutex::new(Weak::new());
    let mut held = DEVICE.lock().unwrap_or_else(|e| e.into_inner());
    if let Some(d) = held.upgrade() {
        // A removed device (a driver reset) is replaced for the sessions opened from now on.
        // SAFETY: a plain getter of a live device.
        if unsafe { d.device.GetDeviceRemovedReason() }.is_ok() {
            return Ok(d);
        }
    }
    let levels: [D3D_FEATURE_LEVEL; 4] =
        [D3D_FEATURE_LEVEL_11_1, D3D_FEATURE_LEVEL_11_0, D3D_FEATURE_LEVEL_10_1, D3D_FEATURE_LEVEL_10_0];
    let mut last = String::new();
    // No hardware device (a remote session, the basic display driver): WARP decodes on the CPU.
    for driver in [D3D_DRIVER_TYPE_HARDWARE, D3D_DRIVER_TYPE_WARP] {
        let (mut device, mut context) = (None, None);
        // SAFETY: out pointers written by the call.
        let made = unsafe {
            D3D11CreateDevice(
                None,
                driver,
                HMODULE::default(),
                D3D11_CREATE_DEVICE_VIDEO_SUPPORT | D3D11_CREATE_DEVICE_BGRA_SUPPORT,
                Some(&levels),
                D3D11_SDK_VERSION,
                Some(&mut device),
                None,
                Some(&mut context),
            )
        };
        let (Some(device), Some(context)) = (device, context) else {
            last = made.err().map(|e| e.to_string()).unwrap_or_default();
            continue;
        };
        // The engine's worker threads and the render threads share it.
        if let Ok(mt) = device.cast::<ID3D11Multithread>() {
            // SAFETY: a plain setter.
            let _ = unsafe { mt.SetMultithreadProtected(true) };
        }
        let mut token = 0u32;
        let mut manager = None;
        // SAFETY: out pointers written by the call; the device handed to the manager (which references it).
        let manager = unsafe {
            MFCreateDXGIDeviceManager(&mut token, &mut manager)
                .and_then(|()| manager.ok_or_else(|| ::windows_core::Error::from(HRESULT(-1))))
                .and_then(|m| m.ResetDevice(&device, token).map(|()| m))
        };
        match manager {
            Ok(manager) => {
                // SAFETY: getters of the device's DXGI adapter.
                let luid = unsafe {
                    device.cast::<IDXGIDevice>().ok().and_then(|d| d.GetAdapter().ok()).and_then(|a| a.GetDesc().ok())
                }
                .map(|desc| {
                    let mut b = [0u8; 8];
                    b[..4].copy_from_slice(&desc.AdapterLuid.LowPart.to_le_bytes());
                    b[4..].copy_from_slice(&desc.AdapterLuid.HighPart.to_le_bytes());
                    b
                });
                let d = Arc::new(Device { device, context, manager, luid });
                *held = Arc::downgrade(&d);
                return Ok(d);
            }
            Err(e) => last = e.to_string(),
        }
    }
    Err(format!("no Direct3D 11 device ({last})"))
}

// ---- PROPVARIANTs ----

/// A PROPVARIANT's value read by `read`, the variant cleared after.
fn with_variant<T>(v: ::windows_core::Result<PROPVARIANT>, read: impl FnOnce(&PROPVARIANT) -> Option<T>) -> Option<T> {
    let mut v = v.ok()?;
    let out = read(&v);
    // SAFETY: a variant the call gave us, cleared once.
    let _ = unsafe { PropVariantClear(&mut v) };
    out
}

fn variant_u64(v: &PROPVARIANT) -> Option<u64> {
    // SAFETY: the union read as its type says.
    unsafe {
        let a = &v.Anonymous.Anonymous;
        match a.vt {
            VT_UI8 => Some(a.Anonymous.uhVal),
            VT_UI4 => Some(a.Anonymous.ulVal as u64),
            VT_I8 => Some(a.Anonymous.hVal as u64),
            _ => None,
        }
    }
}

fn variant_string(v: &PROPVARIANT) -> Option<String> {
    // SAFETY: the union read as its type says; the string is the variant's, alive until it is cleared.
    unsafe {
        let a = &v.Anonymous.Anonymous;
        (a.vt == VT_LPWSTR && !a.Anonymous.pwszVal.is_null()).then(|| a.Anonymous.pwszVal.to_string().ok())?
    }
    .filter(|s| !s.is_empty())
}

fn variant_guid(v: &PROPVARIANT) -> Option<GUID> {
    // SAFETY: the union read as its type says; the GUID is the variant's.
    unsafe {
        let a = &v.Anonymous.Anonymous;
        (a.vt == VT_CLSID && !a.Anonymous.puuid.is_null()).then(|| *a.Anonymous.puuid)
    }
}

fn i8_variant(value: i64) -> PROPVARIANT {
    let mut v = PROPVARIANT::default();
    // SAFETY: a zeroed variant made a VT_I8 one (nothing to free).
    unsafe {
        (*v.Anonymous.Anonymous).vt = VT_I8;
        (*v.Anonymous.Anonymous).Anonymous.hVal = value;
    }
    v
}

fn stream_u64(ex: &IMFMediaEngineEx, stream: u32, key: &GUID) -> Option<u64> {
    // SAFETY: a getter of a live engine.
    with_variant(unsafe { ex.GetStreamAttribute(stream, key) }, variant_u64)
}

fn stream_string(ex: &IMFMediaEngineEx, stream: u32, key: &GUID) -> Option<String> {
    // SAFETY: as above.
    with_variant(unsafe { ex.GetStreamAttribute(stream, key) }, variant_string)
}

fn is_major(ex: &IMFMediaEngineEx, stream: u32, major: &GUID) -> bool {
    // SAFETY: as above.
    with_variant(unsafe { ex.GetStreamAttribute(stream, &MF_MT_MAJOR_TYPE) }, variant_guid).as_ref() == Some(major)
}

/// (stage 17 V6d) The variant on screen while the engine adapts: of those shown at `shown` (the frames' size), the
/// one the video stream's current type is — its stored size and pixels' shape, then its average bitrate, nearest —
/// so that two variants of one size are told apart; none when no variant is that size.
fn playing_variant(
    variants: &[kompoz_media_engine::streaming::StreamTrack],
    shown: (i32, i32),
    ex: Option<&IMFMediaEngineEx>,
) -> Option<usize> {
    let mut candidates: Vec<usize> = (0..variants.len()).filter(|&i| variants[i].display_size() == shown).collect();
    if candidates.len() > 1
        && let Some(ex) = ex
        && let Some(stream) = (0..stream_count(ex)).find(|&i| is_major(ex, i, &MFMediaType_Video))
    {
        let pair = |key: &GUID| stream_u64(ex, stream, key).map(|s| ((s >> 32) as i64, (s & 0xffff_ffff) as i64));
        // The stored size and the pixels' shape, where they tell (an adaptive source may give its decoder's size).
        if let Some((w, h)) = pair(&MF_MT_FRAME_SIZE) {
            let (n, d) = pair(&MF_MT_PIXEL_ASPECT_RATIO).unwrap_or((1, 1));
            let same: Vec<usize> = candidates
                .iter()
                .copied()
                .filter(|&i| {
                    let t = &variants[i];
                    let sar = t
                        .attributes
                        .get("sar")
                        .and_then(|s| s.split_once(':'))
                        .and_then(|(a, b)| Some((a.trim().parse::<i64>().ok()?, b.trim().parse::<i64>().ok()?)));
                    let (a, b) = sar.unwrap_or((1, 1));
                    i64::from(t.width) == w && i64::from(t.height) == h && a * d == b * n
                })
                .collect();
            if !same.is_empty() {
                candidates = same;
            }
        }
        if candidates.len() > 1
            && let Some(rate) = stream_u64(ex, stream, &MF_MT_AVG_BITRATE).filter(|&r| r > 0)
        {
            candidates.sort_by_key(|&i| variants[i].bitrate.abs_diff(rate));
            candidates.truncate(1);
        }
    }
    candidates.first().copied()
}

/// The codec's MIME type of the engine's stream (its media type's `MF_MT_SUBTYPE`), as Android names them.
fn stream_mime(ex: &IMFMediaEngineEx, stream: u32) -> Option<String> {
    // SAFETY: as above.
    let subtype = with_variant(unsafe { ex.GetStreamAttribute(stream, &MF_MT_SUBTYPE) }, variant_guid)?;
    // (stage 18) a stream KompozR's decoder decodes has our subtype: the codec's named
    let subtype = media_decoder::public_subtype(subtype);
    kompoz_media_engine::codec_mime::of_media_foundation(subtype.data1, subtype.data2, subtype.data3, subtype.data4)
        .map(str::to_string)
}

fn stream_count(ex: &IMFMediaEngineEx) -> u32 {
    // SAFETY: as above.
    unsafe { ex.GetNumberOfStreams() }.unwrap_or(0)
}

/// The engine's audio streams' indices, in order.
fn audio_streams(ex: &IMFMediaEngineEx) -> Vec<u32> {
    (0..stream_count(ex)).filter(|&i| is_major(ex, i, &MFMediaType_Audio)).collect()
}

// ---- Errors ----

const fn win32(code: u32) -> i32 {
    // HRESULT_FROM_WIN32.
    ((code & 0xFFFF) | 0x8007_0000) as i32
}

/// Media Foundation's error code and extended HRESULT as one of the contract's kinds (Nucleus's `classify`).
fn classify(code: i32, hr: i32) -> SessionErrorKind {
    let source = [
        win32(ERROR_FILE_NOT_FOUND.0),
        win32(ERROR_PATH_NOT_FOUND.0),
        win32(ERROR_ACCESS_DENIED.0),
        win32(ERROR_INVALID_NAME.0),
        MF_E_UNSUPPORTED_SCHEME.0,
        MF_E_UNSUPPORTED_BYTESTREAM_TYPE.0,
        MF_E_INVALID_FILE_FORMAT.0,
    ];
    if source.contains(&hr) {
        return SessionErrorKind::Source;
    }
    let codec = [
        MF_E_TOPO_CODEC_NOT_FOUND.0,
        MF_E_UNSUPPORTED_FORMAT.0,
        MF_E_INVALIDMEDIATYPE.0,
        MF_E_TRANSFORM_NOT_POSSIBLE_FOR_CURRENT_MEDIATYPE_COMBINATION.0,
    ];
    if codec.contains(&hr) {
        return SessionErrorKind::Codec;
    }
    let hu = hr as u32;
    // NS_E_SERVER_NOT_FOUND: what the network source reports, after its retries, for a host that refuses or doesn't
    // answer.
    if hu == 0xC00D_0035 {
        return SessionErrorKind::Network;
    }
    // HTTP_E_STATUS_* (0x8019xxxx): the server answered, the resource is the problem.
    if hu & 0xFFFF_0000 == 0x8019_0000 {
        return SessionErrorKind::Source;
    }
    // WinINet / WinHTTP transport errors: the connection is.
    if hu & 0xFFFF_F000 == 0x8007_2000 || hr == MF_E_NET_TIMEOUT.0 || hr == MF_E_NETWORK_RESOURCE_FAILURE.0 {
        return SessionErrorKind::Network;
    }
    match code {
        c if c == MF_MEDIA_ENGINE_ERR_NETWORK.0 => SessionErrorKind::Network,
        c if c == MF_MEDIA_ENGINE_ERR_DECODE.0 => SessionErrorKind::Codec,
        c if c == MF_MEDIA_ENGINE_ERR_SRC_NOT_SUPPORTED.0 => SessionErrorKind::Source,
        _ => SessionErrorKind::Unknown,
    }
}

// ---- Sources ----

/// What `uri` is opened as: the engine's URL (a path made a `file:` URL), whether it is a local file, whether that
/// file is missing.
fn engine_url(uri: &str) -> (String, bool, bool) {
    let lower = uri.to_ascii_lowercase();
    if lower.starts_with("file:") {
        let path = percent_decode(uri.trim_start_matches("file:").trim_start_matches('/'));
        let missing = !std::path::Path::new(&path).is_file() && !std::path::Path::new(&format!("/{path}")).is_file();
        return (uri.to_string(), true, missing);
    }
    if uri.contains("://") {
        return (uri.to_string(), false, false);
    }
    let path = std::path::absolute(uri).unwrap_or_else(|_| uri.into());
    let missing = !path.is_file();
    let text = path.display().to_string().replace('\\', "/");
    let mut url = String::from("file:///");
    for b in text.trim_start_matches('/').bytes() {
        if b.is_ascii_alphanumeric() || b"/:-._~".contains(&b) {
            url.push(b as char);
        } else {
            url.push_str(&format!("%{b:02X}"));
        }
    }
    (url, true, missing)
}

fn percent_decode(s: &str) -> String {
    let bytes = s.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%'
            && i + 2 < bytes.len()
            && let Ok(v) = u8::from_str_radix(std::str::from_utf8(&bytes[i + 1..i + 3]).unwrap_or(""), 16)
        {
            out.push(v);
            i += 3;
            continue;
        }
        out.push(bytes[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// The MIME type of a source by its extension (when the source says none).
fn mime_for(uri: &str) -> Option<&'static str> {
    let path = uri.split(['?', '#']).next().unwrap_or(uri).to_ascii_lowercase();
    let ext = path.rsplit_once('.').map(|(_, e)| e)?;
    Some(match ext {
        "mp4" | "m4v" => "video/mp4",
        "mkv" => "video/x-matroska",
        "webm" => "video/webm",
        "mov" => "video/quicktime",
        "avi" => "video/x-msvideo",
        "wmv" => "video/x-ms-wmv",
        "ts" => "video/mp2t",
        "m4a" => "audio/mp4",
        "mp3" => "audio/mpeg",
        "aac" => "audio/aac",
        "wav" => "audio/wav",
        "flac" => "audio/flac",
        "wma" => "audio/x-ms-wma",
        "m3u8" => "application/vnd.apple.mpegurl",
        "mpd" => "application/dash+xml",
        _ => return None,
    })
}

/// The headers as the proxy takes them.
fn header_list(headers: &BTreeMap<String, String>) -> Vec<(String, String)> {
    headers.iter().map(|(k, v)| (k.clone(), v.clone())).collect()
}

// ---- Pictures ----

/// `rgba` (`w` × `h`) turned clockwise by `degrees` (0, 90, 180, 270): the turned picture and its size.
fn turned(rgba: Vec<u8>, w: usize, h: usize, degrees: u32) -> (usize, usize, Vec<u8>) {
    if degrees.is_multiple_of(360) || w == 0 || h == 0 {
        return (w, h, rgba);
    }
    let (ow, oh) = if degrees % 180 == 90 { (h, w) } else { (w, h) };
    let mut out = vec![0u8; rgba.len()];
    for y in 0..h {
        for x in 0..w {
            let (tx, ty) = match degrees % 360 {
                90 => (h - 1 - y, x),
                180 => (w - 1 - x, h - 1 - y),
                _ => (y, w - 1 - x),
            };
            let (s, d) = ((y * w + x) * 4, (ty * ow + tx) * 4);
            out[d..d + 4].copy_from_slice(&rgba[s..s + 4]);
        }
    }
    (ow, oh, out)
}

// ---- Subtitles ----

#[derive(Clone, Debug, PartialEq)]
struct TextTrack {
    language: Option<String>,
    label: Option<String>,
    /// Its format's MIME type.
    mime: &'static str,
}

#[derive(Clone, Debug, PartialEq)]
struct Cue {
    track: usize,
    start_ms: i64,
    end_ms: i64,
    text: String,
}

#[derive(Default)]
struct Text {
    tracks: Vec<TextTrack>,
    /// The audio tracks as the container describes them (their names and the default one: Media Foundation's MPEG-4
    /// source reads a name one character too long, and selects the last audio track rather than the file's
    /// default).
    audio: Vec<media_text::AudioTrack>,
    cues: Vec<Cue>,
    /// The track chosen (an index of `tracks`), -1 for none.
    choice: i32,
    /// Its cues are being read (asked once a track was chosen).
    read_asked: bool,
    reported: Vec<String>,
}

/// The media's bytes as the subtitles' reader reads them: a local file, or an HTTP source read by ranges (through
/// the header proxy when there are headers), given up once the session is released.
struct MediaBytes {
    source: Box<dyn ReadSeek + Send>,
    running: Arc<Shared>,
}

trait ReadSeek: std::io::Read + std::io::Seek {}
impl<T: std::io::Read + std::io::Seek> ReadSeek for T {}

impl MediaBytes {
    fn open(session: &Arc<Shared>) -> Option<MediaBytes> {
        let url = &session.url;
        let source: Box<dyn ReadSeek + Send> = if session.is_file {
            Box::new(std::fs::File::open(local_path(url)?).ok()?)
        } else if url.to_ascii_lowercase().starts_with("http") {
            Box::new(HttpSource { url: url.clone(), pos: 0, open: None })
        } else {
            return None;
        };
        Some(MediaBytes { source, running: session.clone() })
    }

    fn check(&self) -> std::io::Result<()> {
        if self.running.running.load(Ordering::Acquire) { Ok(()) } else { Err(std::io::Error::other("released")) }
    }
}

impl std::io::Read for MediaBytes {
    fn read(&mut self, buffer: &mut [u8]) -> std::io::Result<usize> {
        self.check()?;
        self.source.read(buffer)
    }
}

impl std::io::Seek for MediaBytes {
    fn seek(&mut self, to: std::io::SeekFrom) -> std::io::Result<u64> {
        self.check()?;
        self.source.seek(to)
    }
}

/// A file URL's path.
fn local_path(url: &str) -> Option<std::path::PathBuf> {
    let rest = url.get(..5).filter(|s| s.eq_ignore_ascii_case("file:")).map(|_| &url[5..])?;
    Some(percent_decode(rest.trim_start_matches('/')).into())
}

/// How far ahead a read skips by reading on rather than with a new request.
const HTTP_SKIP: u64 = 1 << 20;

/// An HTTP resource read by ranges (`Range: bytes=<pos>-`, a new request where a seek goes elsewhere; a server that
/// ignores ranges is read from its start).
struct HttpSource {
    url: String,
    pos: u64,
    /// The request being read and the position its body is at.
    open: Option<(super::http::Request, u64)>,
}

// SAFETY: WinHTTP's handles may be used from any thread (one at a time: the source is used by one thread).
unsafe impl Send for HttpSource {}

impl std::io::Read for HttpSource {
    fn read(&mut self, buffer: &mut [u8]) -> std::io::Result<usize> {
        let failed = |e: String| std::io::Error::other(e);
        loop {
            let pos = self.pos;
            if matches!(&self.open, Some((_, at)) if *at > pos || pos - *at > HTTP_SKIP) {
                self.open = None;
            }
            if self.open.is_none() {
                let range = vec![("Range".to_string(), format!("bytes={}-", self.pos))];
                let request = super::http::request(&self.url, "GET", &range).map_err(failed)?;
                let at = match request.status {
                    206 => self.pos,
                    200 => 0,
                    416 => return Ok(0),
                    status => return Err(failed(format!("HTTP {status}"))),
                };
                self.open = Some((request, at));
                continue;
            }
            let Some((request, at)) = &mut self.open else { continue };
            if *at < self.pos {
                // Read on to the position, dropping what is passed.
                let mut skipped = vec![0u8; (self.pos - *at).min(64 * 1024) as usize];
                let n = request.read(&mut skipped).map_err(failed)?;
                if n == 0 {
                    return Ok(0);
                }
                *at += n as u64;
                continue;
            }
            let n = request.read(buffer).map_err(failed)?;
            *at += n as u64;
            self.pos += n as u64;
            return Ok(n);
        }
    }
}

impl std::io::Seek for HttpSource {
    fn seek(&mut self, to: std::io::SeekFrom) -> std::io::Result<u64> {
        self.pos = match to {
            std::io::SeekFrom::Start(p) => p,
            std::io::SeekFrom::Current(d) => self.pos.checked_add_signed(d).ok_or(std::io::ErrorKind::InvalidInput)?,
            std::io::SeekFrom::End(_) => return Err(std::io::ErrorKind::Unsupported.into()),
        };
        Ok(self.pos)
    }
}

// ---- Sessions ----

/// A texture frames are transferred into (stage 17 V7): shared with the renderer (an NT handle; `busy` while a frame
/// of it is the renderer's), or read back through its staging copy.
struct Target {
    texture: ID3D11Texture2D,
    staging: Option<ID3D11Texture2D>,
    handle: ::windows::Win32::Foundation::HANDLE,
    /// The engine's writes, waited for before a shared frame is handed over.
    done: ID3D11Query,
    busy: Arc<AtomicBool>,
    /// What it was made for: size, HDR (half floats), shared.
    shape: (u32, u32, bool, bool),
    /// What the renderer keeps its import by.
    id: u64,
}

impl Target {
    fn new(device: &Device, shape: (u32, u32, bool, bool)) -> Option<Target> {
        static NEXT: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);
        let (w, h, hdr, shared) = shape;
        let mut desc = D3D11_TEXTURE2D_DESC {
            Width: w,
            Height: h,
            MipLevels: 1,
            ArraySize: 1,
            Format: if hdr { DXGI_FORMAT_R16G16B16A16_FLOAT } else { DXGI_FORMAT_R8G8B8A8_UNORM },
            SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
            Usage: D3D11_USAGE_DEFAULT,
            BindFlags: (D3D11_BIND_RENDER_TARGET.0 | D3D11_BIND_SHADER_RESOURCE.0) as u32,
            CPUAccessFlags: 0,
            MiscFlags: if shared {
                (D3D11_RESOURCE_MISC_SHARED.0 | D3D11_RESOURCE_MISC_SHARED_NTHANDLE.0) as u32
            } else {
                0
            },
        };
        let (mut texture, mut staging, mut done) = (None, None, None);
        // SAFETY: a texture and a query made on the shared device, out pointers written.
        unsafe {
            device.device.CreateTexture2D(&desc, None, Some(&mut texture)).ok()?;
            device
                .device
                .CreateQuery(&D3D11_QUERY_DESC { Query: D3D11_QUERY_EVENT, MiscFlags: 0 }, Some(&mut done))
                .ok()?;
        }
        let texture = texture?;
        let mut handle = ::windows::Win32::Foundation::HANDLE::default();
        if shared {
            // SAFETY: the texture was made shared with an NT handle; the handle is ours (closed by drop).
            handle = unsafe {
                texture
                    .cast::<IDXGIResource1>()
                    .ok()?
                    .CreateSharedHandle(None, DXGI_SHARED_RESOURCE_READ.0, None)
                    .ok()?
            };
        } else {
            desc.Usage = D3D11_USAGE_STAGING;
            desc.BindFlags = 0;
            desc.MiscFlags = 0;
            desc.CPUAccessFlags = D3D11_CPU_ACCESS_READ.0 as u32;
            // SAFETY: as above.
            unsafe { device.device.CreateTexture2D(&desc, None, Some(&mut staging)) }.ok()?;
        }
        Some(Target {
            texture,
            staging,
            handle,
            done: done?,
            busy: Arc::new(AtomicBool::new(false)),
            shape,
            id: NEXT.fetch_add(1, Ordering::Relaxed) << 8,
        })
    }
}

impl Drop for Target {
    fn drop(&mut self) {
        if !self.handle.is_invalid() && !self.handle.0.is_null() {
            // SAFETY: the texture's shared handle, ours, closed once (an import made of it keeps the memory).
            let _ = unsafe { ::windows::Win32::Foundation::CloseHandle(self.handle) };
        }
    }
}

// SAFETY: as the device's: Direct3D 11 objects of a multithread-protected device, used under the session's lock.
unsafe impl Send for Target {}

/// What engine commands and the render thread share under the session's lock.
struct Inner {
    engine: Option<IMFMediaEngine>,
    engine_ex: Option<IMFMediaEngineEx>,
    device: Option<Arc<Device>>,
    /// The textures frames are transferred into (a ring: one is written while the renderer reads others).
    targets: Vec<Target>,
    seek_issued_at: Instant,
    /// A paused exact seek's target, until a frame follows it.
    frame_wanted_ms: i64,
    frame_wanted_since: Option<Instant>,
    frame_retries: u32,
    /// When the audio stream wanted was last asked for.
    audio_asked_at: Instant,
    closest_sync: bool,
    /// (stage 17 V7) A native layer's visual the frames are presented into instead (its swapchain).
    native: Option<NativeTarget>,
    /// (stage 18) The time (100 ns) of the last frame of KompozR's decoders shown: the media engine's
    /// `OnVideoStreamTick` says a frame is new more than once (a Radeon's Windows 11, playing and paused), and the
    /// link hands each frame over once — asked again, the frame shown stays, not the engine's conversion of it.
    own_shown: Option<i64>,
    /// (stage 18) The wait for the link's frames: [`LinkWait`].
    wait: LinkWait,
}

/// (stage 18) How long a session whose frames come from the link holds its last (or shows none yet) while the engine
/// has a frame the link has none for: then the engine's is shown until the link's come again — the decoder gave
/// the video effect no frame at all, or stopped giving them. (A loop's or a seek's flush is a few frames' wait.)
const STARVED: Duration = Duration::from_millis(300);

/// (stage 18) A session's wait for the link's frames (its frames the link's: KompozR's decoders', the video effect's
/// copies of Windows' decoders'). Never no picture: a link that has had no frame for [`STARVED`] while the engine had
/// one falls back to the engine's frames, until the link's come again.
#[derive(Debug, Default)]
struct LinkWait {
    /// Since when, and at what time (100 ns) last, the engine has had a frame the link has none for (the frame shown
    /// held meanwhile).
    waiting: Option<(Instant, i64)>,
    /// The engine's frames shown: the link had none for [`STARVED`].
    fallback: bool,
}

impl LinkWait {
    /// At a tick of the engine's: whether the link's frames are shown (`supplies`: the link gives the session's
    /// frames), and the time of the engine's frame to show now if the wait just ran out (`pushed_since`: whether
    /// the link has had a frame since a moment).
    fn tick(&mut self, supplies: bool, pushed_since: impl Fn(Instant) -> bool) -> (bool, Option<i64>) {
        if !supplies {
            *self = LinkWait::default();
            return (false, None);
        }
        let mut ran_out = None;
        if !self.fallback
            && let Some((since, at)) = self.waiting
            && since.elapsed() >= STARVED
            && !pushed_since(since)
        {
            self.fallback = true;
            ran_out = Some(at);
        }
        (!self.fallback, ran_out)
    }

    /// The engine's frame at `pts` shown or held: a frame of the link's for it (`linked`) ends the wait (and the
    /// fallback: whether it did, returned); a new time the link has none for (`held`: not the time of the frame
    /// shown) starts it, or carries it on.
    fn shown(&mut self, pts: i64, linked: bool, held: bool) -> bool {
        if linked {
            let was = self.fallback;
            *self = LinkWait::default();
            return was;
        }
        if held {
            self.waiting = Some((self.waiting.map_or_else(Instant::now, |(since, _)| since), pts));
        }
        false
    }
}

/// (stage 17 V7) A native layer's DirectComposition visual and the composition swapchain on the engine's device shown
/// in it: the engine's frames transferred into its back buffer and presented — composited by the system under the
/// app's content, nothing copied to the app. (stage 18) The layer is the picture as the app lays it out (its content
/// scale applied: `FillBounds` stretches it); `TransferVideoFrame` keeps the video's shape (it letterboxes into a
/// buffer of another), so the engine's frames go into buffers of the video's shape and the swapchain's visual is
/// scaled to the layer by the compositor (nothing scaled where the shapes agree); KompozR's renderer draws its
/// frames stretched into buffers of the layer's size.
struct NativeTarget {
    visual: usize,
    /// The layer's size, px.
    size: (u32, u32),
    swapchain: IDXGISwapChain1,
    /// Its buffers' size, px (the layer's, or the video's shape: see [`engine_buffer`]).
    buffer: (u32, u32),
    /// The scale the swapchain's visual is shown with (the layer's size over the buffers').
    scale: (f32, f32),
    /// The layer's visual (a reference of ours) and its device.
    layer: IDCompositionVisual2,
    device: IDCompositionDesktopDevice,
    /// The visual of ours under the layer's the swapchain is the content of (scaled to the layer; taken out of it as
    /// the target goes).
    content: IDCompositionVisual2,
    /// Presented again with the current frame (made, resized) even without a new one.
    dirty: bool,
    /// (stage 18) Its buffers are scRGB half floats (an HDR frame of KompozR's on an HDR display), else BGRA.
    hdr: bool,
    /// (stage 18) The texture the layers' renderer draws a frame into (shared with it), copied into the back buffer.
    own: Option<OwnTarget>,
    /// (stage 18) The frame the renderer drew last (drawn again when the window resizes).
    last_own: Option<Arc<GpuVideoFrame>>,
}

/// (stage 18) The size of the buffers the engine's frames of a `video` (its size as shown, px) are transferred into
/// for a layer `layer` px, the compositor scaling them to it: the layer's own where the shapes agree (to a pixel: one
/// to one), else the video's shape (`TransferVideoFrame` letterboxes into another) — at the video's own size, but
/// never past what covers the layer (only scaled down to it there) nor under what fits in it (only scaled up).
fn engine_buffer(layer: (u32, u32), video: (u32, u32)) -> (u32, u32) {
    let (lw, lh) = (f64::from(layer.0.max(1)), f64::from(layer.1.max(1)));
    let (vw, vh) = (f64::from(video.0.max(1)), f64::from(video.1.max(1)));
    if (lw * vh / vw - lh).abs() <= 1.0 || (lh * vw / vh - lw).abs() <= 1.0 {
        return (layer.0.max(1), layer.1.max(1));
    }
    let (fits, covers) = ((lw / vw).min(lh / vh), (lw / vw).max(lh / vh));
    let scale = 1.0f64.clamp(fits, covers);
    let side = |v: f64| ((v * scale).round() as u32).clamp(1, 16_384);
    (side(vw), side(vh))
}

/// (stage 18) A shared texture of the engine's device the layers' renderer draws frames into.
struct OwnTarget {
    texture: ID3D11Texture2D,
    handle: ::windows::Win32::Foundation::HANDLE,
    shape: (u32, u32, bool),
}

impl Drop for OwnTarget {
    fn drop(&mut self) {
        if let Some(r) = layer_renderer() {
            r.forget(ExternalTarget::D3D11(self.handle.0 as usize));
        }
        // SAFETY: the texture's shared handle, ours, closed once (after the renderer let go of its import).
        let _ = unsafe { ::windows::Win32::Foundation::CloseHandle(self.handle) };
    }
}

impl OwnTarget {
    /// A texture `w` × `h` (half floats where `hdr`, else BGRA) the renderer can draw into.
    fn new(device: &Device, (w, h, hdr): (u32, u32, bool)) -> Option<OwnTarget> {
        let desc = D3D11_TEXTURE2D_DESC {
            Width: w,
            Height: h,
            MipLevels: 1,
            ArraySize: 1,
            Format: if hdr { DXGI_FORMAT_R16G16B16A16_FLOAT } else { DXGI_FORMAT_B8G8R8A8_UNORM },
            SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
            Usage: D3D11_USAGE_DEFAULT,
            BindFlags: (D3D11_BIND_RENDER_TARGET.0 | D3D11_BIND_SHADER_RESOURCE.0) as u32,
            CPUAccessFlags: 0,
            MiscFlags: (D3D11_RESOURCE_MISC_SHARED.0 | D3D11_RESOURCE_MISC_SHARED_NTHANDLE.0) as u32,
        };
        let mut texture = None;
        // SAFETY: a shared texture made on the engine's device, its NT handle ours (closed when it goes).
        unsafe {
            device.device.CreateTexture2D(&desc, None, Some(&mut texture)).ok()?;
            let texture = texture?;
            let handle = texture
                .cast::<IDXGIResource1>()
                .ok()?
                .CreateSharedHandle(None, DXGI_SHARED_RESOURCE_READ.0 | DXGI_SHARED_RESOURCE_WRITE.0, None)
                .ok()?;
            Some(OwnTarget { texture, handle, shape: (w, h, hdr) })
        }
    }
}

/// (stage 18) The renderer the native layers' frames are drawn with (KompozR's, on the GPU: its colours, LUTs and
/// tone mapping), made at the first frame one shows; none without a Vulkan device.
fn layer_renderer() -> Option<&'static VideoLayerRenderer> {
    static RENDERER: OnceLock<Option<VideoLayerRenderer>> = OnceLock::new();
    RENDERER.get_or_init(VideoLayerRenderer::spawn).as_ref()
}

/// (stage 18) The peak of the display the windows are on, cd/m², while Windows shows it in HDR (0: SDR), as the
/// window last read it.
static DISPLAY_PEAK: AtomicU32 = AtomicU32::new(0);

/// (stage 18) What the window's monitor shows (its HDR peak; none: SDR): the native layers' frames follow it.
pub(crate) fn set_display_peak(peak: Option<f32>) {
    DISPLAY_PEAK.store(peak.map_or(0, f32::to_bits), Ordering::Relaxed);
}

impl Drop for NativeTarget {
    fn drop(&mut self) {
        // SAFETY: our visual (the swapchain's) taken out of the layer's (DirectComposition's objects are
        // free-threaded), committed.
        unsafe {
            let _ = self.content.SetContent(None::<&::windows_core::IUnknown>);
            let _ = self.layer.RemoveVisual(&self.content);
            let _ = self.device.Commit();
        }
    }
}

impl NativeTarget {
    /// A swapchain on `device` (the engine's), `size` px, the content of a visual of ours under the layer's `visual`
    /// (committed by `composition`).
    fn new(device: &Device, composition: usize, visual: usize, size: (u32, u32)) -> Option<NativeTarget> {
        use ::windows::Win32::Graphics::DirectComposition::{
            DCOMPOSITION_BITMAP_INTERPOLATION_MODE_LINEAR, DCOMPOSITION_BORDER_MODE_HARD,
        };
        let buffer = (size.0.max(1), size.1.max(1));
        let desc = DXGI_SWAP_CHAIN_DESC1 {
            Width: buffer.0,
            Height: buffer.1,
            Format: ::windows::Win32::Graphics::Dxgi::Common::DXGI_FORMAT_B8G8R8A8_UNORM,
            SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
            BufferUsage: DXGI_USAGE_RENDER_TARGET_OUTPUT,
            BufferCount: 2,
            Scaling: DXGI_SCALING_STRETCH,
            SwapEffect: DXGI_SWAP_EFFECT_FLIP_SEQUENTIAL,
            AlphaMode: ::windows::Win32::Graphics::Dxgi::Common::DXGI_ALPHA_MODE_IGNORE,
            ..Default::default()
        };
        // SAFETY: the engine's device's factory (its adapter's parent), a swapchain for composition set as the
        // content of a visual of ours added under the layer's (the visual and its device alive while the layer is:
        // the composable tells none before it goes) — scaled smoothly, its edges hard (nothing under it blended in
        // where it is scaled) —, committed.
        unsafe {
            let dxgi: IDXGIDevice = device.device.cast().ok()?;
            let factory: IDXGIFactory2 = dxgi.GetAdapter().ok()?.GetParent().ok()?;
            let swapchain = factory.CreateSwapChainForComposition(&device.device, &desc, None).ok()?;
            let raw = composition as *mut std::ffi::c_void;
            let composition = IDCompositionDesktopDevice::from_raw_borrowed(&raw)?.clone();
            let raw_visual = visual as *mut std::ffi::c_void;
            let layer = IDCompositionVisual2::from_raw_borrowed(&raw_visual)?.clone();
            let content = composition.CreateVisual().ok()?;
            content.SetBitmapInterpolationMode(DCOMPOSITION_BITMAP_INTERPOLATION_MODE_LINEAR).ok()?;
            content.SetBorderMode(DCOMPOSITION_BORDER_MODE_HARD).ok()?;
            content.SetContent(&swapchain).ok()?;
            layer
                .AddVisual(&content, false, None::<&::windows::Win32::Graphics::DirectComposition::IDCompositionVisual>)
                .ok()?;
            composition.Commit().ok()?;
            Some(NativeTarget {
                visual,
                size,
                swapchain,
                buffer,
                scale: (1.0, 1.0),
                layer,
                device: composition,
                content,
                dirty: true,
                hdr: false,
                own: None,
                last_own: None,
            })
        }
    }

    /// The engine's current frame (`video`: its size as shown, `GetNativeVideoSize`'s) presented, the video's shape
    /// kept in a buffer of that shape ([`engine_buffer`]) the compositor scales to the layer.
    ///
    /// # Safety
    /// `engine` is the session's, under its lock.
    unsafe fn present(&mut self, engine: &IMFMediaEngine, video: (u32, u32)) -> Option<()> {
        let scaled = self.shape(engine_buffer(self.size, video), false);
        let dst = RECT { left: 0, top: 0, right: self.buffer.0 as i32, bottom: self.buffer.1 as i32 };
        let src = MFVideoNormalizedRect { left: 0.0, top: 0.0, right: 1.0, bottom: 1.0 };
        let black = MFARGB { rgbBlue: 0, rgbGreen: 0, rgbRed: 0, rgbAlpha: 255 };
        // SAFETY: the swapchain's back buffer (held only for the transfer), the engine writing its frame into it,
        // then presented (vsync'ed: the render thread paces with it), the visual's new scale committed with it.
        unsafe {
            let buffer: ID3D11Texture2D = self.swapchain.GetBuffer(0).ok()?;
            engine.TransferVideoFrame(&buffer, Some(&src), &dst, Some(&black)).ok()?;
            drop(buffer);
            self.swapchain.Present(1, DXGI_PRESENT(0)).ok().ok()?;
            if scaled {
                let _ = self.device.Commit();
            }
        }
        self.dirty = false;
        Some(())
    }

    /// The layer resized: the frame shown scaled to it at once (committed), presented again (into buffers of the
    /// size it wants) with the next.
    fn resize(&mut self, size: (u32, u32)) {
        if size != self.size {
            self.size = size;
            if self.place() {
                // SAFETY: a commit of the layer's device (free-threaded).
                let _ = unsafe { self.device.Commit() };
            }
        }
        self.dirty = true;
    }

    /// The buffers `buffer` px (made again if they aren't), scRGB half floats where `hdr`, else BGRA (SDR), and the
    /// visual scaled to the layer; true if the scale changed (committed by the caller once the frame is presented).
    fn shape(&mut self, buffer: (u32, u32), hdr: bool) -> bool {
        use ::windows::Win32::Graphics::Dxgi::Common::{
            DXGI_COLOR_SPACE_RGB_FULL_G10_NONE_P709, DXGI_COLOR_SPACE_RGB_FULL_G22_NONE_P709,
        };
        let buffer = (buffer.0.max(1), buffer.1.max(1));
        if buffer != self.buffer || hdr != self.hdr {
            let format = if hdr { DXGI_FORMAT_R16G16B16A16_FLOAT } else { DXGI_FORMAT_B8G8R8A8_UNORM };
            // SAFETY: no reference to the old buffers is held (each is taken only for a transfer or a copy); the
            // colour space set on the swapchain's newer interface.
            unsafe {
                if self.swapchain.ResizeBuffers(0, buffer.0, buffer.1, format, DXGI_SWAP_CHAIN_FLAG(0)).is_ok() {
                    self.buffer = buffer;
                }
                if let Ok(three) = self.swapchain.cast::<IDXGISwapChain3>() {
                    let _ = three.SetColorSpace1(if hdr {
                        DXGI_COLOR_SPACE_RGB_FULL_G10_NONE_P709
                    } else {
                        DXGI_COLOR_SPACE_RGB_FULL_G22_NONE_P709
                    });
                }
            }
            self.hdr = hdr;
        }
        self.place()
    }

    /// The swapchain's visual scaled from its buffers to the layer (not committed); true if the scale changed.
    fn place(&mut self) -> bool {
        let scale =
            (self.size.0.max(1) as f32 / self.buffer.0 as f32, self.size.1.max(1) as f32 / self.buffer.1 as f32);
        if scale == self.scale {
            return false;
        }
        let matrix = windows_numerics::Matrix3x2 { M11: scale.0, M12: 0.0, M21: 0.0, M22: scale.1, M31: 0.0, M32: 0.0 };
        // SAFETY: a setter of our visual, the matrix read during the call.
        if unsafe { self.content.SetTransform2(&matrix) }.is_err() {
            return false;
        }
        self.scale = scale;
        true
    }

    /// (stage 18) `frame` (KompozR's: a decoder's of its own, or one the colour transform applies to) drawn by the
    /// layers' renderer — its own colours, its LUT, HDR tone mapped each scene to its own peak for an SDR display or
    /// kept as scRGB light for an HDR one — filling the layer (buffers of its size, stretched as the renderer draws
    /// it), then presented. False where it can't be (no GPU, the texture not shared with it): the engine's frame is
    /// presented instead.
    fn present_own(&mut self, device: &Device, frame: &Arc<GpuVideoFrame>) -> bool {
        let Some(renderer) = layer_renderer() else { return false };
        let peak = f32::from_bits(DISPLAY_PEAK.load(Ordering::Relaxed));
        let hdr = peak > 0.0 && frame.is_hdr();
        let (w, h) = (self.size.0.max(1), self.size.1.max(1));
        let scaled = self.shape((w, h), hdr);
        if self.own.as_ref().is_none_or(|o| o.shape != (w, h, hdr)) {
            self.own = OwnTarget::new(device, (w, h, hdr));
        }
        let Some(own) = self.own.as_ref().filter(|_| self.buffer == (w, h)) else { return false };
        let (video, encoding, format) = if hdr {
            let video = VideoTarget {
                hdr: true,
                sdr_white_nits: 203.0,
                peak_nits: peak.max(203.0),
                headroom: peak.max(203.0) / 203.0,
                wide_gamut: false,
            };
            (video, Some(HdrEncoding::ScRgb), GpuFormat::Rgba16f)
        } else {
            (VideoTarget::default(), None, GpuFormat::Bgra8)
        };
        let size = (w as i32, h as i32);
        // (filling the layer: it is the picture's shape, its content scale applied)
        let how = LayerDraw { rect: [0.0, 0.0, w as f32, h as f32], video, encoding };
        if !renderer.draw(frame, ExternalTarget::D3D11(own.handle.0 as usize), size, format, how) {
            return false;
        }
        // SAFETY: the renderer is done with the texture (it waited for its GPU); copied into the back buffer (held
        // only for the copy; of the texture's size) on the engine's device, then presented, the visual's new scale
        // committed with it.
        unsafe {
            let Ok(buffer) = self.swapchain.GetBuffer::<ID3D11Texture2D>(0) else { return false };
            device.context.CopyResource(&buffer, &own.texture);
            drop(buffer);
            if self.swapchain.Present(1, DXGI_PRESENT(0)).is_err() {
                return false;
            }
            if scaled {
                let _ = self.device.Commit();
            }
        }
        self.dirty = false;
        self.last_own = Some(frame.clone());
        true
    }
}

/// One session's engine and what its threads share.
struct Shared {
    listener: SessionListener,
    /// Held while reporting; true once released (nothing is reported then).
    released: Mutex<bool>,
    inner: Mutex<Inner>,
    /// The engine itself, for the notifications' reads (released may drop the session's while one runs).
    engine_ref: Mutex<Option<IMFMediaEngine>>,
    output: Option<VideoOutput>,
    /// (stage 17 V9) What the file's container says of its colours (a camera's log, each frame's HDR10+).
    color: crate::media_color::MediaColor,
    uri: String,
    /// The URL the engine and the readers open (through the header proxy when there are headers).
    url: String,
    is_file: bool,
    audio_only: bool,
    /// (stage 18) Whether KompozR's own video decoders play (its tracks' `playable`).
    mode: ExtensionRendererMode,
    /// (stage 18) The session as KompozR's decoders see it (its mode; the frames they decoded for it, shown as
    /// they are instead of the engine's RGB conversion).
    link: Option<Arc<SessionLink>>,
    /// The clockwise degrees the video stream says its frames are turned by (KompozR's decoders' frames are never
    /// turned by the engine).
    stream_turn: AtomicU32,
    running: AtomicBool,
    ready: AtomicBool,
    errored: AtomicBool,
    playing: AtomicBool,
    looping: AtomicBool,
    seek_pending: AtomicBool,
    /// The latest seek asked while one was in flight, -1 for none.
    queued_seek_ms: AtomicI64,
    /// Whether that queued seek is an approximate one (a key-frame seek whose key frame couldn't be found).
    queued_approximate: AtomicBool,
    /// A seek to the key frame closest to this target, for the render thread to find and issue; -1 for none.
    key_seek_ms: AtomicI64,
    /// The source reader key frames are looked up with (the video stream's compressed samples, never decoded),
    /// opened by the render thread at its first key-frame seek.
    key_reader: Mutex<Option<IMFSourceReader>>,
    position_ms: AtomicI64,
    /// Start of the frame last transferred, rounded up; -1 before the first.
    presented_ms: AtomicI64,
    frames_shown: AtomicI64,
    seekable_start: AtomicI64,
    seekable_end: AtomicI64,
    duration_ms: AtomicI64,
    /// Clockwise degrees each frame is turned by here (0 when the engine turns them itself).
    turn: AtomicU32,
    /// (stage 17 V7) The media is HDR, and its metadata: frames in scRGB.
    hdr: Mutex<Option<HdrMetadata>>,
    /// The audio stream selected when it opened (`u32::MAX`: none yet).
    default_audio: AtomicU32,
    reported_size: Mutex<(i32, i32)>,
    text: Mutex<Text>,
    /// The container's audio tracks are known and their default not chosen yet (the render thread chooses it; the
    /// tracks are reported after).
    audio_pending: AtomicBool,
    /// The audio stream asked for and not switched to yet (`u32::MAX`: none). Media Foundation's switch reconfigures
    /// the engine for seconds, and a paused engine whose streams were reselected leaves its next seek unfinished
    /// until it plays: the stream is switched to as playback starts, or while playing once the asks have settled
    /// and no seek is in flight (a choice taken back meanwhile costs nothing). It is reported as selected from the
    /// ask on (nothing is heard of it before).
    audio_wanted: AtomicU32,
    /// One track report at a time: the last delivered is the last read.
    report_tracks_lock: Mutex<()>,
    /// The loudness and equalizer asked for, and the level measured (by the audio effect, when it is in).
    effects: Arc<AudioEffects>,
    /// Silences skipped (fed by the audio effect).
    skipper: Arc<SilenceSkipper>,
    /// Whether the engine took the audio effect (a source whose audio can't go through it plays without).
    effect_in: AtomicBool,
    /// A seek over a silence is in flight: its landing isn't reported (the position simply moves on).
    skip_seek: AtomicBool,
    /// The rate asked (`f32` bits), and whether a silence plays faster than it: where none is known ahead to jump
    /// over (the effect sees the audio only a little before it is heard).
    rate_bits: AtomicU32,
    fast: AtomicBool,
    /// Wakes the render thread (a command), and the reader (a text track chosen, the session released).
    wake: (Mutex<Instant>, Condvar),
    reader_wake: Condvar,
    /// (stage 17 V6a) An adaptive stream's manifest as kompoz-media-engine's formats read it (the engine plays it
    /// itself but tells none of its variants): its video variants are the `v:` tracks, its events (DASH's) delivered
    /// as playback crosses them.
    stream: Mutex<Option<StreamFacts>>,
    /// The variant chosen (an index among the video tracks), -1: the engine's own choice.
    variant_choice: AtomicI64,
    /// The source is being opened again (a variant chosen: the manifest served with it alone): the position to go
    /// back to once it can play, -1 for none; and whether to play then.
    reload_at: AtomicI64,
    reload_play: AtomicBool,
    /// The position to go back to, for the render thread (the notification that tells it can't command the engine).
    reload_resume: AtomicI64,
    events_from: AtomicI64,
    /// The source as opened (a stored download's place, else the item's URI) and its headers.
    source: String,
    source_headers: Vec<(String, String)>,
    /// The source's URL through the header proxy (its port served while this is kept), until the session is released.
    proxied: Mutex<Option<media_proxy::Proxied>>,
}

/// What an adaptive stream's manifest tells that the engine doesn't.
struct StreamFacts {
    format: std::sync::Arc<dyn kompoz_media_engine::streaming::StreamingFormat>,
    /// The manifest's URL after redirects (what its variants were resolved against).
    url: String,
    videos: Vec<kompoz_media_engine::streaming::StreamTrack>,
    events: Vec<kompoz_media_engine::TimedMetadata>,
}

// SAFETY: Media Foundation's media engine and its extensions are free-threaded (every method callable from any
// thread, as its documentation says), as are the device and the textures (see `Device`); what changes in `Shared`
// itself is behind its mutexes and atomics.
unsafe impl Send for Shared {}
// SAFETY: as above.
unsafe impl Sync for Shared {}

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

fn seconds_to_ms(t: f64) -> Option<i64> {
    t.is_finite().then(|| (t * 1000.0).round() as i64)
}

impl Shared {
    /// Reports through the listener unless released (the report lock held meanwhile).
    fn report(&self, what: impl FnOnce(&SessionListener)) {
        let released = lock(&self.released);
        if !*released {
            what(&self.listener);
        }
    }

    fn is_released(&self) -> bool {
        *lock(&self.released)
    }

    fn fail(&self, kind: SessionErrorKind, message: String) {
        if self.errored.swap(true, Ordering::AcqRel) {
            return;
        }
        media_log(|| format!("error {kind:?}: {message} ({})", self.uri));
        self.report(|l| l.on_error(kind, message));
    }

    /// Wakes the render thread at once, and keeps it polling fast for a while.
    fn wake(&self) {
        *lock(&self.wake.0) = Instant::now() + ACTIVE;
        self.wake.1.notify_all();
    }

    fn engine_ref(&self) -> Option<IMFMediaEngine> {
        lock(&self.engine_ref).clone()
    }

    /// Under the lock. An exact seek lands on the frame containing the target (a key-frame seek is an exact one to
    /// the key frame found); an approximate one wherever the engine finds it quickest (where no key frame could be
    /// found).
    fn issue_seek(&self, inner: &mut Inner, ms: i64, approximate: bool) {
        self.seek_pending.store(true, Ordering::Release);
        inner.seek_issued_at = Instant::now();
        if !self.playing.load(Ordering::Acquire) && !self.audio_only && !approximate {
            if inner.frame_wanted_ms != ms {
                inner.frame_retries = 0;
            }
            inner.frame_wanted_ms = ms;
            inner.frame_wanted_since = None;
        }
        let mode = if approximate { MF_MEDIA_ENGINE_SEEK_MODE_APPROXIMATE } else { MF_MEDIA_ENGINE_SEEK_MODE_NORMAL };
        let t = ms.max(0) as f64 / 1000.0;
        // SAFETY: the session's engine, under its lock.
        unsafe {
            if let Some(ex) = &inner.engine_ex {
                let _ = ex.SetCurrentTimeEx(t, mode);
            } else if let Some(e) = &inner.engine {
                let _ = e.SetCurrentTime(t);
            }
        }
        self.position_ms.store(ms, Ordering::Release);
    }

    /// Under the lock: `ms` issued now, or queued behind the seek in flight (the engine drops one issued mid-seek).
    fn seek_or_queue(&self, inner: &mut Inner, ms: i64, approximate: bool) {
        if self.seek_pending.load(Ordering::Acquire) {
            // The render thread issues it once the current one landed.
            self.queued_approximate.store(approximate, Ordering::Release);
            self.queued_seek_ms.store(ms, Ordering::Release);
            self.position_ms.store(ms, Ordering::Release);
        } else {
            self.issue_seek(inner, ms, approximate);
        }
    }

    /// The key frame of the video stream closest to `ms` (its start, in ms), read by the session's key-frame reader:
    /// the reader is moved to the target — a source starts reading at the key frame at or before it — and its
    /// compressed samples are read on to the first key frame after it. None where the source can't be read so (no
    /// video stream, a source a reader can't open).
    ///
    /// Media Foundation's own approximate seek mode can't stand in for this: the position it lands on is the target
    /// itself, wherever decoding started.
    fn closest_key_frame(&self, ms: i64) -> Option<i64> {
        let mut slot = lock(&self.key_reader);
        if slot.is_none() {
            // SAFETY: a source reader of the session's URL, kept by the session (used under this lock only); only
            // its first video stream read, in its native (compressed) type.
            *slot = unsafe {
                let reader = MFCreateSourceReaderFromURL(&::windows_core::HSTRING::from(self.url.as_str()), None).ok();
                reader.filter(|r| {
                    let _ = r.SetStreamSelection(MF_SOURCE_READER_ALL_STREAMS.0 as u32, false);
                    r.SetStreamSelection(MF_SOURCE_READER_FIRST_VIDEO_STREAM.0 as u32, true).is_ok()
                })
            };
        }
        let reader = slot.as_ref()?;
        let video = MF_SOURCE_READER_FIRST_VIDEO_STREAM.0 as u32;
        // 100 ns units.
        let target = ms.max(0) * 10_000;
        let (mut before, mut after) = (None, None);
        // SAFETY: the session's key-frame reader, under its lock; the out values written; each sample's attribute
        // read.
        unsafe {
            reader.SetCurrentPosition(&GUID::zeroed(), &i8_variant(target)).ok()?;
            for _ in 0..KEY_FRAME_SEARCH {
                let (mut flags, mut at) = (0u32, 0i64);
                let mut sample = None;
                if reader.ReadSample(video, 0, None, Some(&mut flags), Some(&mut at), Some(&mut sample)).is_err() {
                    break;
                }
                if let Some(sample) = sample
                    && sample.GetUINT32(&MFSampleExtension_CleanPoint).is_ok_and(|c| c != 0)
                {
                    if at <= target {
                        before = Some(at);
                    } else {
                        after = Some(at);
                        break;
                    }
                }
                if flags & (MF_SOURCE_READERF_ENDOFSTREAM.0 | MF_SOURCE_READERF_ERROR.0) as u32 != 0 {
                    break;
                }
            }
        }
        media_log(|| format!("key frames around {ms} ms: {before:?}, {after:?} (100 ns)"));
        let key = match (before, after) {
            (Some(b), Some(a)) => {
                if target - b <= a - target {
                    b
                } else {
                    a
                }
            }
            (b, a) => b.or(a)?,
        };
        Some((key + 5_000) / 10_000)
    }

    // ---- Ready ----

    fn report_ready(&self, engine: &IMFMediaEngine) {
        if self.ready.load(Ordering::Acquire) || self.is_released() {
            return;
        }
        let ex = engine.cast::<IMFMediaEngineEx>().ok();
        // SAFETY: getters of a live engine (the notification's own reference).
        let (duration, has_video, has_audio) = unsafe {
            (engine.GetDuration(), !self.audio_only && engine.HasVideo().as_bool(), engine.HasAudio().as_bool())
        };
        let duration_ms = if duration.is_finite() && duration > 0.0 { (duration * 1000.0) as i64 } else { 0 };
        let (mut w, mut h) = (0u32, 0u32);
        if has_video {
            // SAFETY: as above, the sizes written.
            let _ = unsafe { engine.GetNativeVideoSize(Some(&mut w), Some(&mut h)) };
        }
        let mut mime = None;
        let mut bitrate = 0i64;
        let mut fps = 0f32;
        let (mut channels, mut rate) = (0i32, 0i32);
        let mut turn = 0u32;
        let mut default_audio = None;
        // (the engine's stream attributes, else — where it doesn't give them — a local file's own types as a source
        // reader reads them)
        let read_once = std::cell::OnceCell::new();
        let read = || read_once.get_or_init(|| if self.is_file { source_facts(&self.url) } else { None }).clone();
        let mut stored = None;
        if let Some(ex) = &ex {
            // SAFETY: as above.
            mime = with_variant(unsafe { ex.GetPresentationAttribute(&MF_PD_MIME_TYPE) }, variant_string);
            for key in [&MF_PD_AUDIO_ENCODING_BITRATE, &MF_PD_VIDEO_ENCODING_BITRATE] {
                // SAFETY: as above.
                bitrate += with_variant(unsafe { ex.GetPresentationAttribute(key) }, variant_u64).unwrap_or(0) as i64;
            }
            for i in 0..stream_count(ex) {
                if is_major(ex, i, &MFMediaType_Video) {
                    if let Some(r) = stream_u64(ex, i, &MF_MT_FRAME_RATE) {
                        fps = ratio(r);
                    }
                    if let Some(r) = stream_u64(ex, i, &MF_MT_VIDEO_ROTATION) {
                        turn = r as u32 % 360;
                    }
                    stored = stream_u64(ex, i, &MF_MT_FRAME_SIZE).map(|s| ((s >> 32) as u32, s as u32));
                    // (stage 17 V7) HDR (PQ: MFVideoTransFunc_2084 = 15, HLG = 16): its frames in scRGB half floats.
                    let transfer = stream_u64(ex, i, &MF_MT_TRANSFER_FUNCTION).unwrap_or(0);
                    if let Some(link) = &self.link {
                        link.set_stream_transfer(transfer as u32);
                    }
                    if transfer == 15 || transfer == 16 {
                        let level = |key| stream_u64(ex, i, key).map_or(0.0, |v| v as f32);
                        let hdr = HdrMetadata {
                            max_mastering_luminance: level(&MF_MT_MAX_MASTERING_LUMINANCE),
                            min_mastering_luminance: level(&MF_MT_MIN_MASTERING_LUMINANCE) * 0.0001,
                            max_content_light_level: level(&MF_MT_MAX_LUMINANCE_LEVEL),
                            max_frame_average_light_level: level(&MF_MT_MAX_FRAME_AVERAGE_LUMINANCE_LEVEL),
                            ..HdrMetadata::default()
                        };
                        *lock(&self.hdr) = Some(hdr);
                    }
                } else if is_major(ex, i, &MFMediaType_Audio) {
                    // SAFETY: as above.
                    let selected = unsafe { ex.GetStreamSelection(i) }.is_ok_and(|b| b.as_bool());
                    if selected && default_audio.is_none() {
                        default_audio = Some(i);
                        channels = stream_u64(ex, i, &MF_MT_AUDIO_NUM_CHANNELS).unwrap_or(0) as i32;
                        rate = stream_u64(ex, i, &MF_MT_AUDIO_SAMPLES_PER_SECOND).unwrap_or(0) as i32;
                    }
                }
            }
        }
        if has_video
            && (stored.is_none() || fps == 0.0)
            && let Some(f) = read()
        {
            stored = stored.or(f.stored);
            if turn == 0 {
                turn = f.rotation % 360;
            }
            if fps == 0.0 {
                fps = f.fps;
            }
        }
        if has_audio
            && channels == 0
            && let Some(f) = read()
        {
            (channels, rate) = (f.channels, f.sample_rate);
        }
        // (decoders' own frames are as stored, whoever decoded them: turned by the renderer)
        let stream_turn = turn;
        // The engine may turn the frames itself: its native size is then the turned one.
        if turn % 180 == 90 && stored.is_some_and(|(sw, sh)| sw != sh && (w, h) == (sh, sw)) {
            turn = 0;
        }
        self.default_audio.store(default_audio.unwrap_or(u32::MAX), Ordering::Release);
        self.stream_turn.store(stream_turn, Ordering::Release);
        self.turn.store(turn, Ordering::Release);
        let (dw, dh) = if turn % 180 == 90 { (h as i32, w as i32) } else { (w as i32, h as i32) };
        *lock(&self.reported_size) = (dw, dh);
        self.duration_ms.store(duration_ms, Ordering::Release);
        let info = MediaInfo {
            duration_ms,
            width: dw,
            height: dh,
            has_video,
            has_audio,
            title: None,
            mime_type: mime.or_else(|| mime_for(&self.uri).map(str::to_string)),
            bitrate: (bitrate > 0).then_some(bitrate),
            frame_rate: (fps > 0.0).then_some(fps),
            audio_channels: (channels > 0).then_some(channels),
            audio_sample_rate: (rate > 0).then_some(rate),
        };
        media_log(|| format!("ready {}: {info:?} turn {turn}", self.uri));
        {
            let released = lock(&self.released);
            if *released || self.ready.swap(true, Ordering::AcqRel) {
                return;
            }
            self.listener.on_ready(info);
        }
        self.report_tracks();
        self.wake();
    }

    /// Under the lock, once the engine is ready and the container's audio tracks are known: the file's default
    /// audio track selected (the first one where none is marked), as every engine starts.
    fn choose_default_audio(&self, inner: &Inner) {
        let Some(ex) = inner.engine_ex.clone() else { return };
        let container = lock(&self.text).audio.clone();
        let audio = audio_streams(&ex);
        if container.len() != audio.len() || audio.is_empty() {
            return;
        }
        let chosen = audio[container.iter().position(|a| a.default).unwrap_or(0)];
        self.default_audio.store(chosen, Ordering::Release);
        // SAFETY: the session's engine, under its lock.
        let selected: Vec<u32> =
            audio.iter().copied().filter(|&i| unsafe { ex.GetStreamSelection(i) }.is_ok_and(|b| b.as_bool())).collect();
        if selected != [chosen] {
            media_log(|| format!("audio stream {chosen} is the default (the engine had {selected:?})"));
            self.audio_wanted.store(chosen, Ordering::Release);
        }
    }

    /// Under the lock: `chosen` the one audio stream playing, unless it already is.
    fn select_audio_stream(&self, inner: &Inner, chosen: u32) {
        let Some(ex) = inner.engine_ex.clone() else { return };
        let audio = audio_streams(&ex);
        // SAFETY: the session's engine, under its lock.
        let selected: Vec<u32> =
            audio.iter().copied().filter(|&i| unsafe { ex.GetStreamSelection(i) }.is_ok_and(|b| b.as_bool())).collect();
        if selected == [chosen] {
            return;
        }
        media_log(|| format!("audio stream {chosen} selected (the engine had {selected:?})"));
        // SAFETY: as above.
        unsafe {
            for &i in &audio {
                let _ = ex.SetStreamSelection(i, i == chosen);
            }
            let _ = ex.ApplyStreamSelections();
        }
    }

    /// The manifest's events playback crossed since it was last looked at, once each (a seek back starts over).
    fn deliver_events(&self) {
        let position = self.position_ms.load(Ordering::Acquire);
        let from = self.events_from.swap(position, Ordering::AcqRel);
        if position < from || !self.ready.load(Ordering::Acquire) {
            return;
        }
        let due: Vec<kompoz_media_engine::TimedMetadata> = lock(&self.stream)
            .as_ref()
            .map(|f| {
                f.events
                    .iter()
                    .filter(|e| e.presentation_time_ms > from && e.presentation_time_ms <= position)
                    .cloned()
                    .collect()
            })
            .unwrap_or_default();
        for e in due {
            self.report(|l| l.on_timed_metadata(e));
        }
    }

    /// The tracks (the picture's, the audio streams, the subtitles), reported.
    fn report_tracks(&self) {
        // (while the default audio track is still to be chosen, the render thread reports once it is)
        if !self.ready.load(Ordering::Acquire) || self.is_released() || self.audio_pending.load(Ordering::Acquire) {
            return;
        }
        let container = lock(&self.text).audio.clone();
        let _order = lock(&self.report_tracks_lock);
        let mut tracks = Vec::new();
        {
            // (the engine's own reference, not under the session's lock: this runs inside notifications too, while
            // the render thread may hold the lock waiting on the engine)
            let Some(engine) = self.engine_ref() else { return };
            let engine_ex = engine.cast::<IMFMediaEngineEx>().ok();
            // (each at the size it is shown: what the frames' size is compared with; and as stored)
            let variants: Vec<kompoz_media_engine::streaming::StreamTrack> =
                lock(&self.stream).as_ref().map(|f| f.videos.clone()).unwrap_or_default();
            // (the picture's codec, as the engine's video stream's type says)
            let video_mime = engine_ex.as_ref().and_then(|ex| {
                let stream = (0..stream_count(ex)).find(|&i| is_major(ex, i, &MFMediaType_Video))?;
                stream_mime(ex, stream)
            });
            if !self.audio_only && variants.len() > 1 {
                // An adaptive stream's variants: the chosen one, else the one on screen.
                let shown = *lock(&self.reported_size);
                let choice = self.variant_choice.load(Ordering::Acquire);
                let playing = if choice >= 0 {
                    usize::try_from(choice).ok()
                } else {
                    playing_variant(&variants, shown, engine_ex.as_ref())
                };
                for (i, t) in variants.iter().enumerate() {
                    let (vw, vh) = t.display_size();
                    let mut v = MediaTrack::new(format!("v:{i}"), TrackType::VIDEO);
                    (v.width, v.height, v.bitrate) = (vw, vh, t.bitrate.min(i32::MAX as u64) as i32);
                    v.selected = playing == Some(i);
                    v.sample_mime_type = t.sample_mime_type().or_else(|| video_mime.clone());
                    v.playable = v.sample_mime_type.as_deref().is_none_or(|m| media_decoder::plays_video(self.mode, m));
                    tracks.push(v);
                }
            } else if !self.audio_only
                // SAFETY: a getter of the session's engine (free-threaded).
                && unsafe { engine.HasVideo() }.as_bool()
            {
                let (w, h) = *lock(&self.reported_size);
                let mut v = MediaTrack::new("v:0", TrackType::VIDEO);
                v.width = w;
                v.height = h;
                v.selected = true;
                v.playable = video_mime.as_deref().is_none_or(|m| media_decoder::plays_video(self.mode, m));
                v.sample_mime_type = video_mime;
                tracks.push(v);
            }
            if let Some(ex) = &engine_ex {
                let audio = audio_streams(ex);
                // The container's description of each, where it lists as many (the engine's streams are its tracks
                // in order).
                let described = container.len() == audio.len();
                for (n, &i) in audio.iter().enumerate() {
                    let mut a = MediaTrack::new(format!("a:{i}"), TrackType::AUDIO);
                    a.sample_mime_type = stream_mime(ex, i);
                    // (stage 18) Windows' decoder or KompozR's, as the mode says
                    a.playable =
                        a.sample_mime_type.as_deref().is_none_or(|m| media_sound_decoder::plays_sound(self.mode, m));
                    a.label = stream_string(ex, i, &MF_SD_STREAM_NAME);
                    a.language = stream_string(ex, i, &MF_SD_LANGUAGE);
                    if described {
                        a.label = container[n].label.clone();
                        a.language = a.language.or_else(|| container[n].language.clone());
                    }
                    a.selected = match self.audio_wanted.load(Ordering::Acquire) {
                        // SAFETY: as above.
                        u32::MAX => unsafe { ex.GetStreamSelection(i) }.is_ok_and(|b| b.as_bool()),
                        // (the default, switched to as it plays)
                        chosen => i == chosen,
                    };
                    tracks.push(a);
                }
            }
        }
        {
            let text = lock(&self.text);
            for (n, t) in text.tracks.iter().enumerate() {
                let mut track = MediaTrack::new(format!("t:{n}"), TrackType::TEXT);
                track.label = t.label.clone();
                track.language = t.language.clone();
                track.selected = text.choice == n as i32;
                track.sample_mime_type = Some(t.mime.to_string());
                tracks.push(track);
            }
        }
        self.report(|l| l.on_tracks(tracks));
    }

    /// The cues of the chosen track containing the position, reported when they changed.
    fn report_cues(&self, position_ms: i64) {
        let cues = {
            let mut text = lock(&self.text);
            let choice = text.choice;
            let now: Vec<String> = if choice < 0 {
                Vec::new()
            } else {
                text.cues
                    .iter()
                    .filter(|c| c.track as i32 == choice && c.start_ms <= position_ms && position_ms < c.end_ms)
                    .map(|c| c.text.clone())
                    .collect()
            };
            if now == text.reported {
                return;
            }
            text.reported = now.clone();
            now
        };
        self.report(|l| l.on_cues(cues));
    }

    // ---- The render thread ----

    fn render_loop(self: Arc<Self>) {
        while self.running.load(Ordering::Acquire) {
            // A source opened again (a variant chosen) can play: back to where it was (not the app's seek), playing
            // again if it was.
            let resume = self.reload_resume.swap(-1, Ordering::AcqRel);
            if resume >= 0 {
                let mut inner = lock(&self.inner);
                if let Some(engine) = inner.engine.clone().filter(|_| !self.is_released()) {
                    self.skip_seek.store(true, Ordering::Release);
                    self.seek_or_queue(&mut inner, resume, false);
                    if self.reload_play.load(Ordering::Acquire) {
                        // SAFETY: the session's engine, under its lock.
                        let _ = unsafe { engine.Play() };
                    }
                }
                drop(inner);
                self.report_tracks();
            }
            self.deliver_events();
            // A key-frame seek: its key frame found here (reading the source outside the session's lock: the UI
            // thread's commands never wait on it), then sought to exactly.
            let key_seek = self.key_seek_ms.swap(-1, Ordering::AcqRel);
            if key_seek >= 0 {
                let key = self.closest_key_frame(key_seek);
                let mut inner = lock(&self.inner);
                // (a seek asked meanwhile owns the position)
                if self.key_seek_ms.load(Ordering::Acquire) < 0 && !self.is_released() {
                    match key {
                        Some(key) => self.seek_or_queue(&mut inner, key, false),
                        None => self.seek_or_queue(&mut inner, key_seek, true),
                    }
                }
            }
            let mut frame: Option<Arc<GpuVideoFrame>> = None;
            let mut seek_landed = false;
            let mut tracks_changed = false;
            let mut idle;
            {
                let mut inner = lock(&self.inner);
                if !self.running.load(Ordering::Acquire) {
                    break;
                }
                idle = !self.playing.load(Ordering::Acquire);
                if let Some(engine) = inner.engine.clone().filter(|_| self.ready.load(Ordering::Acquire)) {
                    // SAFETY: the session's engine (and device), under its lock; the textures are the session's.
                    unsafe {
                        // Some sources (ASF) don't always answer a seek with SEEKED: once the engine is no longer
                        // seeking, the seek is over whatever it said.
                        if self.seek_pending.load(Ordering::Acquire)
                            && !engine.IsSeeking().as_bool()
                            && inner.seek_issued_at.elapsed() > SEEK_SETTLE
                        {
                            self.seek_pending.store(false, Ordering::Release);
                            if self.queued_seek_ms.load(Ordering::Acquire) < 0 {
                                seek_landed = true;
                            }
                        }
                        let queued = self.queued_seek_ms.load(Ordering::Acquire);
                        if queued >= 0 && !self.seek_pending.load(Ordering::Acquire) {
                            self.queued_seek_ms.store(-1, Ordering::Release);
                            let approximate = self.queued_approximate.load(Ordering::Acquire);
                            self.issue_seek(&mut inner, queued, approximate);
                        }
                        // A live stream (no finite duration): its seekable window.
                        if !engine.GetDuration().is_finite()
                            && let Ok(range) = engine.GetSeekable()
                            && range.GetLength() > 0
                            && let (Ok(a), Ok(b)) = (range.GetStart(0), range.GetEnd(range.GetLength() - 1))
                        {
                            self.seekable_start.store((a * 1000.0) as i64, Ordering::Release);
                            self.seekable_end.store((b * 1000.0) as i64, Ordering::Release);
                        }
                        let seeking = self.seek_pending.load(Ordering::Acquire)
                            || self.queued_seek_ms.load(Ordering::Acquire) >= 0;
                        if !seeking && let Some(ms) = seconds_to_ms(engine.GetCurrentTime()) {
                            self.position_ms.store(ms, Ordering::Release);
                            // Over the silence playback is in, if one worth it is known (the effect sees the audio
                            // as the engine decodes it, ahead of what is heard).
                            let playing = self.playing.load(Ordering::Acquire);
                            let fast_now = self.fast.load(Ordering::Acquire);
                            if playing
                                && !fast_now
                                && let Some(target) = self.skipper.jump_from(ms)
                            {
                                media_log(|| format!("silence skipped to {target} ms"));
                                self.skip_seek.store(true, Ordering::Release);
                                self.issue_seek(&mut inner, target, false);
                            } else {
                                // None known ahead: the silence going on plays fast until the sound is back.
                                let fast = playing && self.skipper.silent_now(ms, fast_now);
                                if fast != self.fast.swap(fast, Ordering::AcqRel) {
                                    let rate = f32::from_bits(self.rate_bits.load(Ordering::Acquire));
                                    let rate = if fast { rate * SKIP_FAST_RATE } else { rate };
                                    media_log(|| format!("silence at {ms} ms: fast {fast}"));
                                    let _ = engine.SetPlaybackRate(rate as f64);
                                }
                            }
                        }
                        idle &= !seeking;
                        // The audio stream asked for while playing, once the asks have settled and no seek is in
                        // flight.
                        let wanted = self.audio_wanted.load(Ordering::Acquire);
                        if wanted != u32::MAX && self.playing.load(Ordering::Acquire) && !seeking {
                            if inner.audio_asked_at.elapsed() >= AUDIO_SETTLE {
                                self.audio_wanted.store(u32::MAX, Ordering::Release);
                                self.select_audio_stream(&inner, wanted);
                                tracks_changed = true;
                            } else {
                                idle = false;
                            }
                        }
                        if self.audio_pending.load(Ordering::Acquire) {
                            self.choose_default_audio(&inner);
                            self.audio_pending.store(false, Ordering::Release);
                            tracks_changed = true;
                        }
                        if !self.audio_only && engine.HasVideo().as_bool() {
                            frame = self.transfer(&mut inner, &engine);
                        }
                        // A paused exact seek is over when the frame at its target is transferred; if none comes
                        // once it landed, it is issued again.
                        let wanted = inner.frame_wanted_ms;
                        let presented = self.presented_ms.load(Ordering::Acquire);
                        if wanted >= 0
                            && (self.playing.load(Ordering::Acquire)
                                || (frame.is_some() && (presented - wanted).abs() <= SEEK_FRAME_TOLERANCE_MS))
                        {
                            inner.frame_wanted_ms = -1;
                        } else if wanted >= 0 && !seeking {
                            idle = false;
                            match inner.frame_wanted_since {
                                None => inner.frame_wanted_since = Some(Instant::now()),
                                Some(since) if since.elapsed() > SEEK_FRAME_RETRY => {
                                    inner.frame_retries += 1;
                                    if inner.frame_retries <= SEEK_FRAME_RETRIES {
                                        // Seeking to the same time again does nothing: through another position first
                                        // (its SEEKED a superseded one's, not reported), then back.
                                        media_log(|| format!("seek to {wanted} again: no frame"));
                                        let detour = if wanted >= SEEK_DETOUR_MS { 0 } else { wanted + SEEK_DETOUR_MS };
                                        self.seek_pending.store(true, Ordering::Release);
                                        inner.seek_issued_at = Instant::now();
                                        self.queued_approximate.store(false, Ordering::Release);
                                        self.queued_seek_ms.store(wanted, Ordering::Release);
                                        inner.frame_wanted_since = None;
                                        let t = detour as f64 / 1000.0;
                                        if let Some(ex) = &inner.engine_ex {
                                            let _ = ex.SetCurrentTimeEx(t, MF_MEDIA_ENGINE_SEEK_MODE_NORMAL);
                                        } else {
                                            let _ = engine.SetCurrentTime(t);
                                        }
                                    } else {
                                        inner.frame_wanted_ms = -1;
                                    }
                                }
                                Some(_) => {}
                            }
                        }
                    }
                }
            }
            // Reports outside the lock.
            if tracks_changed {
                self.report_tracks();
            }
            if let Some(frame) = frame {
                self.frames_shown.fetch_add(1, Ordering::AcqRel);
                if let Some(output) = &self.output
                    && !self.is_released()
                {
                    let size = frame.display_size;
                    output.publish_video(frame);
                    let changed = {
                        let mut reported = lock(&self.reported_size);
                        std::mem::replace(&mut *reported, size) != size
                    };
                    if changed {
                        // An adaptive stream switched its resolution.
                        self.report(|l| l.on_video_size(size.0, size.1));
                        self.report_tracks();
                    }
                }
            }
            if seek_landed && !self.skip_seek.swap(false, Ordering::AcqRel) {
                let at = self.position_ms.load(Ordering::Acquire);
                self.report(|l| l.on_seek_completed(at));
            }
            if self.ready.load(Ordering::Acquire) {
                self.report_cues(self.position_ms.load(Ordering::Acquire));
            }
            let guard = lock(&self.wake.0);
            let active = Instant::now() < *guard;
            let tick = if idle && !active { IDLE_TICK } else { TICK };
            let _ = self.wake.1.wait_timeout(guard, tick);
        }
    }

    /// The engine's new frame, if it has one, for the GPU: a shared texture the renderer imports, or (where it
    /// can't) read back into memory. Under the lock.
    ///
    /// # Safety
    /// `engine` is the session's, `inner` its locked state.
    unsafe fn transfer(&self, inner: &mut Inner, engine: &IMFMediaEngine) -> Option<Arc<GpuVideoFrame>> {
        let mut pts = 0i64;
        // SAFETY: the raw call (S_FALSE, no new frame, is a success the binding wouldn't tell apart).
        let hr = unsafe { (Interface::vtable(engine).OnVideoStreamTick)(Interface::as_raw(engine), &mut pts) };
        // (stage 17 V7) A native layer's window: the frame presented there, nothing handed to the output. (stage 18)
        // KompozR's decoders' frames, and every frame while a colour transform or a look applies, drawn by its
        // renderer; the engine's own presented by the engine otherwise — but for a stream stored turned the engine
        // doesn't turn (TransferVideoFrame gives the stored picture: a phone's portrait clip shown on its side),
        // drawn by the renderer turned upright.
        // (stage 18) Where the session's frames come from the link (KompozR's decoders', the video effect's copies of
        // Windows' decoders'), a time it has none for holds the frame shown: the engine's conversion of it (Windows'
        // video processor's: HDR tone mapped to SDR, chroma filled from padding...) is never shown in its place.
        // (stage 18) Never no picture: a link that has had no frame for STARVED while the engine had one falls back to
        // the engine's (its frame then shown, whether the engine tells it new or not).
        let link = self.link.as_ref();
        let (supplied, ran_out) =
            inner.wait.tick(link.is_some_and(|l| l.supplies_frames()), |t| link.is_some_and(|l| l.pushed_since(t)));
        let mut hr = hr;
        if let Some(at) = ran_out {
            media_log(|| format!("{}: no frame of the decoder's for {STARVED:?}: the media engine's shown", self.uri));
            if hr != HRESULT(0) {
                (hr, pts) = (HRESULT(0), at);
            }
        }
        if inner.native.as_ref().is_some_and(|n| hr == HRESULT(0) || n.dirty) {
            let mut fresh = hr == HRESULT(0);
            let mut frame = None;
            if fresh && pts >= 0 {
                frame = self.link.as_ref().and_then(|l| l.frame_at(pts)).map(|own| self.own_frame(own, pts));
                // (the same frame told again: KompozR's, already presented, stays)
                fresh = frame.is_some() || (inner.own_shown != Some(pts) && !supplied);
                self.waited(inner, pts, frame.is_some(), supplied);
                inner.own_shown = if frame.is_some() { Some(pts) } else { inner.own_shown.filter(|_| !fresh) };
                let turned = !self.turn.load(Ordering::Acquire).is_multiple_of(360);
                if fresh && frame.is_none() && (turned || self.output.as_ref().is_some_and(|o| o.has_transform())) {
                    // SAFETY: as this function's.
                    frame = unsafe { self.server_frame(inner, engine, pts) };
                }
            }
            if let (Some(f), Some(output)) = (frame.as_ref(), self.output.as_ref()) {
                output.apply_transform(f);
            }
            let device = inner.device.clone();
            let native = inner.native.as_mut()?;
            let again = if fresh { None } else { native.last_own.clone() };
            let shown = frame.or(again);
            let had = shown.is_some();
            if let (Some(f), Some(device)) = (shown, device)
                && native.present_own(&device, &f)
            {
                if fresh && pts >= 0 {
                    self.presented_ms.store((pts + 9_999) / 10_000, Ordering::Release);
                }
                return None;
            }
            // (none of the link's to show yet: the layer waits for the first)
            if supplied && !had {
                return None;
            }
            native.last_own = None;
            if native.hdr {
                native.own = None;
            }
            let (mut w, mut h) = (0u32, 0u32);
            // SAFETY: a getter, the sizes written; the engine's frame presented under the lock.
            unsafe {
                if engine.GetNativeVideoSize(Some(&mut w), Some(&mut h)).is_ok() && w > 0 && h > 0 {
                    let _ = native.present(engine, (w, h));
                    if hr == HRESULT(0) && pts >= 0 {
                        self.presented_ms.store((pts + 9_999) / 10_000, Ordering::Release);
                    }
                }
            }
            return None;
        }
        if hr != HRESULT(0) || inner.native.is_some() {
            return None;
        }
        // (stage 18) A frame of KompozR's decoders: shown as decoded (its own colours, layout and dynamic HDR
        // metadata; the engine's conversion has only Media Foundation's colours, and 10-bit RGB or averaged chroma
        // for some layouts).
        if pts >= 0
            && let Some(own) = self.link.as_ref().and_then(|l| l.frame_at(pts))
        {
            self.presented_ms.store((pts + 9_999) / 10_000, Ordering::Release);
            self.waited(inner, pts, true, supplied);
            inner.own_shown = Some(pts);
            return Some(self.own_frame(own, pts));
        }
        if pts >= 0 {
            self.waited(inner, pts, false, supplied);
        }
        // (the frame of KompozR's at this time told again: it is on screen already; none for it: the last stays)
        if inner.own_shown == Some(pts) || supplied {
            return None;
        }
        inner.own_shown = None;
        // SAFETY: as this function's.
        let frame = unsafe { self.server_frame(inner, engine, pts) };
        if frame.is_some() && pts >= 0 {
            self.presented_ms.store((pts + 9_999) / 10_000, Ordering::Release);
        }
        frame
    }

    /// (stage 18) The wait for the link's frames kept ([`LinkWait::shown`]): `linked`, a frame of the link's shown at
    /// `pts`; held, else, where the link's frames are shown and the one shown isn't `pts`'s.
    fn waited(&self, inner: &mut Inner, pts: i64, linked: bool, supplied: bool) {
        let held = supplied && inner.own_shown != Some(pts);
        if inner.wait.shown(pts, linked, held) {
            media_log(|| format!("{}: the decoder's frames again", self.uri));
        }
    }

    /// The engine's frame at `pts` transferred into a texture of ours (shared with the renderer where it can be, else
    /// read back), as a frame the renderer converts.
    ///
    /// # Safety
    /// As [`transfer`](Shared::transfer)'s.
    unsafe fn server_frame(&self, inner: &mut Inner, engine: &IMFMediaEngine, pts: i64) -> Option<Arc<GpuVideoFrame>> {
        let (mut w, mut h) = (0u32, 0u32);
        // SAFETY: a getter, the sizes written.
        unsafe { engine.GetNativeVideoSize(Some(&mut w), Some(&mut h)) }.ok()?;
        if w == 0 || h == 0 {
            return None;
        }
        let device = inner.device.clone()?;
        let hdr = *lock(&self.hdr);
        let imports = kompoz_graphics::video::video_imports();
        let shared = device.luid.is_some() && imports.d3d11_adapter_luid == device.luid;
        let shape = (w, h, hdr.is_some(), shared);
        if inner.targets.first().is_none_or(|t| t.shape != shape) {
            // (GetNativeVideoSize is the shown size: its pixels' aspect ratio applied — CI's facts, V6d.)
            media_log(|| {
                let (mut ax, mut ay) = (0u32, 0u32);
                // SAFETY: a getter, the ratio written.
                let _ = unsafe { engine.GetVideoAspectRatio(Some(&mut ax), Some(&mut ay)) };
                let streams = inner.engine_ex.as_ref().map(|ex| {
                    (0..stream_count(ex))
                        .filter(|&i| is_major(ex, i, &MFMediaType_Video))
                        .map(|i| {
                            let size = stream_u64(ex, i, &MF_MT_FRAME_SIZE).map(|s| (s >> 32, s & 0xffff_ffff));
                            let par = stream_u64(ex, i, &MF_MT_PIXEL_ASPECT_RATIO).map(|s| (s >> 32, s & 0xffff_ffff));
                            format!("stream {i}: size {size:?} pixels {par:?}")
                        })
                        .collect::<Vec<_>>()
                });
                format!("frames of {}: native {w}x{h}, aspect {ax}:{ay}, {streams:?}", self.uri)
            });
        }
        inner.targets.retain(|t| t.shape == shape);
        // A texture the renderer is done with (or a new one: at most four in flight).
        let index = match inner.targets.iter().position(|t| !t.busy.load(Ordering::Acquire)) {
            Some(i) => i,
            None if inner.targets.len() < 4 => {
                inner.targets.push(Target::new(&device, shape)?);
                inner.targets.len() - 1
            }
            None => return None,
        };
        let target = &mut inner.targets[index];
        let src = MFVideoNormalizedRect { left: 0.0, top: 0.0, right: 1.0, bottom: 1.0 };
        let dst = RECT { left: 0, top: 0, right: w as i32, bottom: h as i32 };
        let black = MFARGB { rgbBlue: 0, rgbGreen: 0, rgbRed: 0, rgbAlpha: 255 };
        // SAFETY: the engine writes its frame into our texture (a render target of its device's).
        unsafe { engine.TransferVideoFrame(&target.texture, Some(&src), &dst, Some(&black)) }.ok()?;
        let format = if hdr.is_some() { VideoPixelFormat::Rgba16f } else { VideoPixelFormat::Rgba8 };
        let color = match hdr {
            // (scRGB: linear BT.709, 1.0 = 80 cd/m², past 1 the HDR range.)
            Some(metadata) => VideoColor {
                transfer: ColorTransfer::Linear,
                primaries: ColorPrimaries::Bt709,
                range: ColorRange::Full,
                hdr: Some(metadata),
                ..VideoColor::BT709
            },
            None => VideoColor { range: ColorRange::Full, ..VideoColor::BT709 },
        };
        let mut frame = if shared {
            // The writes waited for (the renderer reads the texture on another API's queue), then handed over.
            // SAFETY: the shared device's immediate context (multithread-protected); the query its own.
            unsafe {
                device.context.End(&target.done);
                device.context.Flush();
                let deadline = Instant::now() + Duration::from_millis(250);
                let context = &device.context;
                // (The raw call: S_FALSE, not done yet, is a success the binding wouldn't tell apart.)
                let pending = || {
                    (Interface::vtable(context).GetData)(
                        Interface::as_raw(context),
                        Interface::as_raw(&target.done),
                        std::ptr::null_mut(),
                        0,
                        0,
                    ) != HRESULT(0)
                };
                while pending() && Instant::now() < deadline {
                    std::thread::yield_now();
                }
            }
            target.busy.store(true, Ordering::Release);
            let busy = target.busy.clone();
            let mut frame = GpuVideoFrame::new(
                w as i32,
                h as i32,
                format,
                color,
                VideoBuffer::D3D11Texture { handle: kompoz_media_engine::NativeHandle(target.handle.0 as usize) },
                Some(Box::new(move || busy.store(false, Ordering::Release))),
            );
            frame.buffer_id = Some(target.id);
            frame
        } else {
            let staging = target.staging.as_ref()?;
            let mut mapped = D3D11_MAPPED_SUBRESOURCE::default();
            // SAFETY: the shared device's immediate context (multithread-protected): the copy, then the staging
            // texture mapped to read (its rows `RowPitch` apart), unmapped after.
            unsafe {
                device.context.CopyResource(staging, &target.texture);
                device.context.Map(staging, 0, D3D11_MAP_READ, 0, Some(&mut mapped)).ok()?;
            }
            let texel = if hdr.is_some() { 8 } else { 4 };
            let (wu, hu, pitch) = (w as usize, h as usize, mapped.RowPitch as usize);
            // SAFETY: the mapped rows, read while mapped.
            let data = unsafe { std::slice::from_raw_parts(mapped.pData as *const u8, pitch * (hu - 1) + wu * texel) }
                .to_vec();
            // SAFETY: as above.
            unsafe { device.context.Unmap(staging, 0) };
            let mut data = data;
            if hdr.is_none() {
                // (The engine leaves the alpha as it was: opaque.)
                for y in 0..hu {
                    for px in data[y * pitch..y * pitch + wu * 4].as_chunks_mut::<4>().0 {
                        px[3] = 255;
                    }
                }
            }
            GpuVideoFrame::from_planes(
                w as i32,
                h as i32,
                format,
                color,
                data,
                vec![PlaneLayout { offset: 0, stride: pitch }],
            )
        };
        // (stage 17 V9) The container's colours: a camera's log (an SDR frame's values are its code values), each
        // frame's HDR10+ (the scRGB frame's tone mapping aims at its scene's peak).
        self.color.apply(&mut frame, (pts >= 0).then_some(pts / 10));
        let turn = self.turn.load(Ordering::Acquire);
        frame.quarter_turns = (turn / 90) as i32 % 4;
        frame.display_size = if turn % 180 == 90 { (h as i32, w as i32) } else { (w as i32, h as i32) };
        Some(Arc::new(frame))
    }

    /// A frame of KompozR's decoders as the session shows it: the container's colours applied, turned as the
    /// stream says.
    fn own_frame(&self, frame: Arc<GpuVideoFrame>, pts: i64) -> Arc<GpuVideoFrame> {
        // (the link hands each frame over once: the only reference)
        let mut frame = match Arc::try_unwrap(frame) {
            Ok(f) => f,
            Err(shared) => return shared,
        };
        self.color.apply(&mut frame, Some(pts / 10));
        // (stage 18) HDR10's static metadata the decoder's type didn't carry: the stream's
        if frame.is_hdr()
            && let Some(stream) = *lock(&self.hdr)
        {
            let mut hdr = frame.color.hdr.unwrap_or_default();
            let fill = |v: &mut f32, from: f32| {
                if *v <= 0.0 {
                    *v = from;
                }
            };
            fill(&mut hdr.max_mastering_luminance, stream.max_mastering_luminance);
            fill(&mut hdr.min_mastering_luminance, stream.min_mastering_luminance);
            fill(&mut hdr.max_content_light_level, stream.max_content_light_level);
            fill(&mut hdr.max_frame_average_light_level, stream.max_frame_average_light_level);
            frame.color.hdr = Some(hdr);
        }
        let turn = self.stream_turn.load(Ordering::Acquire);
        frame.quarter_turns = (turn / 90) as i32 % 4;
        if turn % 180 == 90 {
            frame.display_size = (frame.display_size.1, frame.display_size.0);
        }
        Arc::new(frame)
    }

    // ---- The subtitles' reader ----

    /// The media's subtitle tracks listed (reported with the tracks), then, once a text track is chosen, their cues
    /// read — from the container itself, on a thread of the session's own, until the session is released.
    fn reader_loop(self: Arc<Self>) {
        let listed = match MediaBytes::open(&self).map(|bytes| media_text::read(bytes, false)) {
            Some(Ok(listed)) => listed,
            Some(Err(e)) => return media_log(|| format!("subtitles of {}: {e}", self.uri)),
            None => return,
        };
        if !self.running.load(Ordering::Acquire) {
            return;
        }
        media_log(|| format!("tracks of {}: {:?} {:?}", self.uri, listed.audio, listed.streams));
        let has_text = !listed.streams.is_empty();
        {
            let mut text = lock(&self.text);
            text.tracks = listed
                .streams
                .into_iter()
                .map(|s| TextTrack { language: s.language, label: s.label, mime: s.codec.mime() })
                .collect();
            text.audio = listed.audio;
            if !text.audio.is_empty() {
                self.audio_pending.store(true, Ordering::Release);
            }
        }
        if self.audio_pending.load(Ordering::Acquire) {
            self.wake();
        } else {
            self.report_tracks();
        }
        if !has_text {
            return;
        }
        // Waits for a text track to be chosen.
        {
            let mut text = lock(&self.text);
            while !text.read_asked && self.running.load(Ordering::Acquire) {
                text = self.reader_wake.wait(text).unwrap_or_else(|e| e.into_inner());
            }
        }
        let read = match MediaBytes::open(&self).map(|bytes| media_text::read(bytes, true)) {
            Some(Ok(read)) => read,
            Some(Err(e)) => return media_log(|| format!("subtitles of {}: {e}", self.uri)),
            None => return,
        };
        let cues = read.cues.len();
        lock(&self.text).cues = read
            .cues
            .into_iter()
            .map(|c| Cue { track: c.stream, start_ms: c.start_ms, end_ms: c.end_ms, text: c.text })
            .collect();
        media_log(|| format!("{cues} cues read from {}", self.uri));
        self.wake();
    }
}

// ---- The engine's notifications ----

#[implement(IMFMediaEngineNotify)]
struct Notify {
    session: Weak<Shared>,
}

impl IMFMediaEngineNotify_Impl for Notify_Impl {
    /// A Media Foundation worker thread. Reads and reports only: no session lock, no engine command.
    fn EventNotify(&self, event: u32, param1: usize, param2: u32) -> ::windows_core::Result<()> {
        let Some(s) = self.session.upgrade() else { return Ok(()) };
        if s.is_released() {
            return Ok(());
        }
        let Some(engine) = s.engine_ref() else { return Ok(()) };
        let event = event as i32;
        let ready = s.ready.load(Ordering::Acquire);
        media_log(|| format!("event {event} ({param1}, {param2})"));
        match event {
            e if e == MF_MEDIA_ENGINE_EVENT_CANPLAY.0 => {
                // (opened again for a variant: back where it was, by the render thread)
                let at = s.reload_at.swap(-1, Ordering::AcqRel);
                if at >= 0 {
                    s.reload_resume.store(at, Ordering::Release);
                    s.wake();
                }
                s.report_ready(&engine)
            }
            e if e == MF_MEDIA_ENGINE_EVENT_WAITING.0 && ready => s.report(|l| l.on_buffering(true)),
            e if e == MF_MEDIA_ENGINE_EVENT_PLAYING.0 && ready => s.report(|l| l.on_buffering(false)),
            e if e == MF_MEDIA_ENGINE_EVENT_SEEKED.0 => {
                // The engine's own loop wraps by seeking back to 0: a seek none of ours asked for.
                let ours = s.seek_pending.swap(false, Ordering::AcqRel);
                // A newer seek waits for this one: the render thread issues it; only its SEEKED counts.
                if ours && s.queued_seek_ms.load(Ordering::Acquire) >= 0 {
                    return Ok(());
                }
                if ready {
                    // SAFETY: a getter of the notification's own engine reference.
                    let ms = seconds_to_ms(unsafe { engine.GetCurrentTime() }).unwrap_or(0);
                    s.position_ms.store(ms, Ordering::Release);
                    if ours && s.skip_seek.swap(false, Ordering::AcqRel) {
                        // (a silence jumped over: not the app's seek)
                    } else if !ours && s.looping.load(Ordering::Acquire) {
                        s.report(|l| l.on_looped());
                    } else {
                        s.report(|l| l.on_seek_completed(ms));
                    }
                }
                s.wake();
            }
            e if e == MF_MEDIA_ENGINE_EVENT_TRACKSCHANGE.0 && ready => s.report_tracks(),
            e if e == MF_MEDIA_ENGINE_EVENT_ENDED.0 && ready => {
                if !s.looping.load(Ordering::Acquire) {
                    s.playing.store(false, Ordering::Release);
                    s.report(|l| l.on_ended());
                }
            }
            e if e == MF_MEDIA_ENGINE_EVENT_FORMATCHANGE.0 && ready => s.wake(),
            e if e == MF_MEDIA_ENGINE_EVENT_ERROR.0 => {
                let (mut code, mut hr) = (param1 as i32, param2 as i32);
                // SAFETY: as above.
                if let Ok(error) = unsafe { engine.GetError() } {
                    // SAFETY: getters of the engine's error.
                    unsafe {
                        code = error.GetErrorCode() as i32;
                        hr = match error.GetExtendedErrorCode() {
                            Ok(()) => 0,
                            Err(e) => e.code().0,
                        };
                    }
                }
                let mut kind = classify(code, hr);
                // A source that never became playable, for no reason Media Foundation names: the source is what
                // couldn't be opened (Nucleus's contract: an unrecognised source is a source error).
                if kind == SessionErrorKind::Unknown && !ready {
                    kind = SessionErrorKind::Source;
                }
                let message = if hr == MF_E_NO_AUDIO_PLAYBACK_DEVICE.0 || hr == MF_E_CANNOT_CREATE_SINK.0 {
                    // (a media of sound alone can't play without a device to play it on — the engine can't make its
                    // audio renderer; a video plays silent)
                    format!("no sound device to play the media on (hr 0x{:08X})", hr as u32)
                } else {
                    format!("Media Foundation error {code} (hr 0x{:08X})", hr as u32)
                };
                s.fail(kind, message);
            }
            _ => {}
        }
        Ok(())
    }
}

// ---- The session the player holds ----

struct MfSession {
    shared: Arc<Shared>,
    render: Mutex<Option<std::thread::JoinHandle<()>>>,
}

impl MfSession {
    /// (stage 17 V6a) Plays the variant `index` alone (-1: the engine's own choice again): the source opened again,
    /// its manifest served by the proxy with that variant its only one, and played on from where it was.
    fn choose_variant(&self, index: i64) {
        let sh = &self.shared;
        let url = {
            let facts = lock(&sh.stream);
            let Some(f) = facts.as_ref().filter(|f| f.videos.len() > 1) else { return };
            if index == sh.variant_choice.load(Ordering::Acquire) || index >= f.videos.len() as i64 {
                return;
            }
            match usize::try_from(index).ok().and_then(|i| f.videos.get(i)) {
                Some(keep) => {
                    let (format, base, keep) = (f.format.clone(), f.url.clone(), keep.clone());
                    let filter: media_proxy::ManifestFilter = std::sync::Arc::new(move |text: &str| {
                        format.keep_variant(text, &base, &keep).unwrap_or_else(|| text.to_string())
                    });
                    media_proxy::uri_filtered(&sh.source, &sh.source_headers, filter)
                }
                None => media_proxy::uri_for(&sh.source, &sh.source_headers),
            }
        };
        // (the source opened before served until the engine is told the new one: its requests in flight end)
        let (url, proxied) = (url.url.clone(), url);
        sh.variant_choice.store(index, Ordering::Release);
        self.with_engine(|sh, _inner, engine| {
            sh.reload_at.store(sh.position_ms.load(Ordering::Acquire), Ordering::Release);
            sh.reload_play.store(sh.playing.load(Ordering::Acquire), Ordering::Release);
            media_log(|| format!("variant {index}: opened again as {url}"));
            let source = BSTR::from(url.as_str());
            // SAFETY: the session's engine under its lock; the BSTR lives through the call.
            let _ = unsafe { engine.SetSource(&source) };
        });
        *lock(&sh.proxied) = Some(proxied);
        sh.report_tracks();
    }

    fn with_engine(&self, f: impl FnOnce(&Shared, &mut Inner, &IMFMediaEngine)) {
        let sh = &self.shared;
        let mut inner = lock(&sh.inner);
        if let Some(engine) = inner.engine.clone()
            && !sh.is_released()
        {
            f(sh, &mut inner, &engine);
        }
        drop(inner);
        sh.wake();
    }

    fn select_audio(&self, stream: Option<u32>) {
        self.with_engine(|sh, inner, _| {
            let default = Some(sh.default_audio.load(Ordering::Acquire)).filter(|&a| a != u32::MAX);
            let Some(chosen) = stream.or(default) else { return };
            sh.audio_wanted.store(chosen, Ordering::Release);
            inner.audio_asked_at = Instant::now();
        });
        self.shared.report_tracks();
    }
}

impl PlaybackSession for MfSession {
    /// (stage 17 V7) A native layer's DirectComposition visual: the engine's frames presented into a composition
    /// swapchain of the engine's device, its content (made here, resized as the layer is); none: frames to the
    /// output again.
    fn set_native_surface(&self, surface: Option<kompoz_media_engine::NativeVideoSurface>) -> bool {
        let want = match surface {
            Some(kompoz_media_engine::NativeVideoSurface::DirectComposition { device, visual, width, height }) => {
                Some((device, visual, (width.max(1) as u32, height.max(1) as u32)))
            }
            None => None,
            Some(_) => return false,
        };
        let sh = &self.shared;
        if sh.audio_only {
            return false;
        }
        let mut inner = lock(&sh.inner);
        let ok = match (want, inner.native.as_mut()) {
            (Some((_, visual, size)), Some(native)) if native.visual == visual => {
                native.resize(size);
                true
            }
            (Some((composition, visual, size)), _) => {
                inner.native = None;
                let made = inner.device.clone().and_then(|d| NativeTarget::new(&d, composition, visual, size));
                let ok = made.is_some();
                inner.native = made;
                ok
            }
            (None, _) => {
                inner.native = None;
                true
            }
        };
        drop(inner);
        sh.wake();
        ok
    }

    fn play(&self) {
        self.with_engine(|sh, inner, engine| {
            let chosen = sh.audio_wanted.swap(u32::MAX, Ordering::AcqRel);
            if chosen != u32::MAX {
                sh.select_audio_stream(inner, chosen);
            }
            // SAFETY: the session's engine, under its lock.
            let _ = unsafe { engine.Play() };
            // (Play() puts the default rate back: no silence plays fast from here)
            sh.fast.store(false, Ordering::Release);
            sh.playing.store(true, Ordering::Release);
        });
    }

    fn pause(&self) {
        self.with_engine(|sh, _, engine| {
            // SAFETY: as above.
            let _ = unsafe { engine.Pause() };
            sh.playing.store(false, Ordering::Release);
        });
    }

    fn seek_to(&self, position_ms: i64) {
        self.with_engine(|sh, inner, _| {
            // (the app's seek is reported, even if it lands where a jump over a silence was going)
            sh.skip_seek.store(false, Ordering::Release);
            if inner.closest_sync && !sh.audio_only {
                // The render thread finds the key frame (`with_engine` wakes it).
                sh.position_ms.store(position_ms, Ordering::Release);
                sh.key_seek_ms.store(position_ms, Ordering::Release);
            } else {
                // (an exact seek replaces a key-frame one not issued yet)
                sh.key_seek_ms.store(-1, Ordering::Release);
                sh.seek_or_queue(inner, position_ms, false);
            }
        });
    }

    fn set_seek_mode(&self, mode: SeekMode) {
        lock(&self.shared.inner).closest_sync = mode == SeekMode::CLOSEST_SYNC;
    }

    fn seeks_to_key_frames(&self) -> bool {
        true
    }

    fn set_volume(&self, volume: f32) {
        // SAFETY: as above.
        self.with_engine(|_, _, engine| drop(unsafe { engine.SetVolume(volume as f64) }));
    }

    fn set_rate(&self, rate: f32) {
        self.with_engine(|sh, _, engine| {
            sh.rate_bits.store(rate.to_bits(), Ordering::Release);
            let playing = if sh.fast.load(Ordering::Acquire) { rate * SKIP_FAST_RATE } else { rate };
            // SAFETY: as above. (Play() puts the rate back to the default one: both are set.)
            unsafe {
                let _ = engine.SetDefaultPlaybackRate(rate as f64);
                let _ = engine.SetPlaybackRate(playing as f64);
            }
        });
    }

    fn set_skip_silence(&self, skip: bool) {
        self.shared.skipper.set_enabled(skip);
    }

    fn skips_silence(&self) -> bool {
        self.shared.effect_in.load(Ordering::Acquire)
    }

    fn set_audio_effects(&self, loudness_gain_db: f32, bands: &[EqualizerBand]) {
        self.shared.effects.set(loudness_gain_db, bands);
    }

    fn output_level_db(&self) -> Option<f32> {
        self.shared.effect_in.load(Ordering::Acquire).then(|| self.shared.effects.level_db()).flatten()
    }

    fn loops_natively(&self) -> bool {
        true
    }

    fn set_looping(&self, looping: bool) {
        self.with_engine(|sh, _, engine| {
            sh.looping.store(looping, Ordering::Release);
            // SAFETY: as above (the engine wraps gaplessly).
            let _ = unsafe { engine.SetLoop(looping) };
        });
    }

    fn select_track(&self, id: &str) {
        let Some((kind, index)) = id.split_once(':') else { return };
        let Ok(index) = index.parse::<u32>() else { return };
        match kind {
            "a" => self.select_audio(Some(index)),
            "t" => {
                let sh = &self.shared;
                {
                    let mut text = lock(&sh.text);
                    if index as usize >= text.tracks.len() {
                        return;
                    }
                    text.choice = index as i32;
                    text.read_asked = true;
                }
                sh.reader_wake.notify_all();
                sh.report_tracks();
                sh.report_cues(sh.position_ms.load(Ordering::Acquire));
            }
            "v" => self.choose_variant(index as i64),
            _ => {}
        }
    }

    fn clear_track_selection(&self, r#type: TrackType) {
        match r#type {
            TrackType::AUDIO => self.select_audio(None),
            TrackType::TEXT => {
                let sh = &self.shared;
                lock(&sh.text).choice = -1;
                sh.report_tracks();
                sh.report_cues(0);
            }
            TrackType::VIDEO => self.choose_variant(-1),
        }
    }

    fn position_ms(&self) -> i64 {
        // The render thread's cached value: a getter never waits on the engine.
        self.shared.position_ms.load(Ordering::Acquire)
    }

    fn seekable_ms(&self) -> Option<RangeInclusive<i64>> {
        let (start, end) =
            (self.shared.seekable_start.load(Ordering::Acquire), self.shared.seekable_end.load(Ordering::Acquire));
        (start >= 0 && end > start).then_some(start..=end)
    }

    fn displayed_frame_ms(&self) -> Option<i64> {
        let shown = self.shared.presented_ms.load(Ordering::Acquire);
        (shown >= 0).then_some(shown)
    }

    fn stats(&self) -> PlaybackStats {
        let sh = &self.shared;
        let mut stats = PlaybackStats {
            rendered_frames: sh.frames_shown.load(Ordering::Acquire),
            dropped_frames: 0,
            buffered_ahead_ms: 0,
        };
        let inner = lock(&sh.inner);
        if let Some(engine) = &inner.engine
            && sh.ready.load(Ordering::Acquire)
        {
            if let Some(ex) = &inner.engine_ex {
                stats.dropped_frames =
                    // SAFETY: a getter of the session's engine, under its lock.
                    with_variant(unsafe { ex.GetStatistics(MF_MEDIA_ENGINE_STATISTIC_FRAMES_DROPPED) }, variant_u64)
                        .unwrap_or(0) as i64;
            }
            // The buffered range holding the position: how far it reaches past it.
            // SAFETY: as above.
            let now = unsafe { engine.GetCurrentTime() };
            if now.is_finite()
                // SAFETY: as above.
                && let Ok(ranges) = unsafe { engine.GetBuffered() }
            {
                // SAFETY: as above.
                unsafe {
                    for i in 0..ranges.GetLength() {
                        if let (Ok(a), Ok(b)) = (ranges.GetStart(i), ranges.GetEnd(i))
                            && a <= now + 0.001
                            && now <= b
                        {
                            stats.buffered_ahead_ms = ((b - now) * 1000.0) as i64;
                        }
                    }
                }
            }
        }
        drop(inner);
        // A local file is all there: what remains of it is ahead.
        let (position, duration) = (sh.position_ms.load(Ordering::Acquire), sh.duration_ms.load(Ordering::Acquire));
        if stats.buffered_ahead_ms <= 0 && sh.is_file && duration > position {
            stats.buffered_ahead_ms = duration - position;
        }
        stats
    }

    fn video_output(&self) -> Option<VideoOutput> {
        self.shared.output.clone()
    }

    fn release(&self) {
        let sh = &self.shared;
        {
            let mut released = lock(&sh.released);
            if *released {
                return;
            }
            // From here on nothing is reported: a report in flight finishes first (the lock), the next see this.
            *released = true;
        }
        sh.running.store(false, Ordering::Release);
        sh.wake();
        {
            let _text = lock(&sh.text);
            sh.reader_wake.notify_all();
        }
        if let Some(t) = lock(&self.render).take() {
            let _ = t.join();
        }
        {
            let mut inner = lock(&sh.inner);
            if let Some(engine) = inner.engine.take() {
                // SAFETY: the session's engine, shut down once, under its lock; no thread of ours uses it after.
                let _ = unsafe { engine.Shutdown() };
            }
            inner.engine_ex = None;
            inner.targets.clear();
            inner.device = None;
            *lock(&sh.engine_ref) = None;
        }
        // (the render thread, its only user, has ended: the file let go of now; the engine shut down, the proxy's port
        // closed)
        *lock(&sh.key_reader) = None;
        *lock(&sh.proxied) = None;
        if let Some(output) = &sh.output {
            output.clear();
        }
        media_log(|| format!("released {}", sh.uri));
    }
}

impl Drop for MfSession {
    fn drop(&mut self) {
        self.release();
    }
}

/// Whether a Dolby Vision decoder is installed (Dolby's extension registers a Media Foundation decoder of `dvh1` /
/// `dvhe`).
fn has_dolby_vision_decoder() -> bool {
    static FOUND: OnceLock<bool> = OnceLock::new();
    *FOUND.get_or_init(|| {
        [*b"dvh1", *b"dvhe"].iter().any(|fourcc| {
            let subtype =
                GUID::from_values(u32::from_le_bytes(*fourcc), 0, 0x10, [0x80, 0, 0, 0xAA, 0, 0x38, 0x9B, 0x71]);
            let input = MFT_REGISTER_TYPE_INFO { guidMajorType: MFMediaType_Video, guidSubtype: subtype };
            let mut activates: *mut Option<IMFActivate> = std::ptr::null_mut();
            let mut count = 0u32;
            // SAFETY: an enumeration whose array (and its activation objects) we free.
            unsafe {
                let ok = MFTEnumEx(
                    MFT_CATEGORY_VIDEO_DECODER,
                    MFT_ENUM_FLAG_ALL,
                    Some(&input),
                    None,
                    &mut activates,
                    &mut count,
                )
                .is_ok();
                if !activates.is_null() {
                    for i in 0..count as usize {
                        drop(std::ptr::read(activates.add(i)));
                    }
                    ::windows::Win32::System::Com::CoTaskMemFree(Some(activates as *const std::ffi::c_void));
                }
                ok && count > 0
            }
        })
    })
}

/// Opens `uri` in a new media engine: its session, the outcome reported to `listener`.
fn open_session(
    uri: &str,
    listener: SessionListener,
    headers: &BTreeMap<String, String>,
    audio_only: bool,
    mode: ExtensionRendererMode,
) -> Result<MfSession, (SessionListener, SessionErrorKind, String)> {
    // (stage 17 V6a) A stored download plays from the device.
    let source = kompoz_media_engine::downloads::playable_uri(uri);
    let (url, is_file, missing) = engine_url(&source);
    if missing {
        return Err((listener, SessionErrorKind::Source, "No such file".into()));
    }
    // (stage 17 V9) Dolby Vision: played by the Dolby Vision decoder Windows has with Dolby's extension, else as its
    // compatible base layer (the HEVC decoder reads its colours from the stream: nothing forced, the engine hands
    // its frames converted to RGB), profile 5 refused.
    let mut color = if audio_only {
        crate::media_color::MediaColor::default()
    } else {
        crate::media_color::MediaColor::of_uri(&source, has_dolby_vision_decoder(), |_| true)
    };
    if let Some(why) = color.refused.take() {
        return Err((listener, SessionErrorKind::Codec, why));
    }
    color.forced = None;
    // (kept by the session: its proxy's port served until it is released)
    let proxied = media_proxy::uri_for(&url, &header_list(headers));
    let url = proxied.url.clone();
    let device = if audio_only {
        None
    } else {
        match acquire_device() {
            Ok(d) => Some(d),
            Err(why) => return Err((listener, SessionErrorKind::Unknown, why)),
        }
    };
    let shared = Arc::new(Shared {
        listener,
        released: Mutex::new(false),
        inner: Mutex::new(Inner {
            engine: None,
            engine_ex: None,
            device: device.clone(),
            targets: Vec::new(),
            seek_issued_at: Instant::now(),
            frame_wanted_ms: -1,
            frame_wanted_since: None,
            frame_retries: 0,
            audio_asked_at: Instant::now(),
            closest_sync: false,
            native: None,
            own_shown: None,
            wait: LinkWait::default(),
        }),
        engine_ref: Mutex::new(None),
        output: (!audio_only).then(VideoOutput::new),
        color: color.clone(),
        uri: uri.to_string(),
        url: url.clone(),
        is_file,
        audio_only,
        mode,
        // (an audio-only session's too: KompozR's sound decoders follow its mode)
        link: Some({
            let link = SessionLink::new(mode);
            link.set_color(color.clone());
            // (stage 18) What a file's video stream is as its headers say: the video effect takes Windows' decoders'
            // frames so; ON: one Windows' decoders take but don't decode right (4:4:4, 12 bits...) decoded by ours.
            if !audio_only && let Some(path) = kompoz_media_engine::http::local_path(&source) {
                let (decodes, facts) = file_stream(&path);
                link.set_stream_facts(facts);
                if mode == ExtensionRendererMode::ON && !decodes {
                    media_log(|| {
                        format!("{}: Windows' decoders don't decode its video right: KompozR's", path.display())
                    });
                    link.set_windows_decodes(false);
                }
            }
            link
        }),
        stream_turn: AtomicU32::new(0),
        running: AtomicBool::new(true),
        ready: AtomicBool::new(false),
        errored: AtomicBool::new(false),
        playing: AtomicBool::new(false),
        looping: AtomicBool::new(false),
        seek_pending: AtomicBool::new(false),
        queued_seek_ms: AtomicI64::new(-1),
        queued_approximate: AtomicBool::new(false),
        key_seek_ms: AtomicI64::new(-1),
        key_reader: Mutex::new(None),
        position_ms: AtomicI64::new(0),
        presented_ms: AtomicI64::new(-1),
        frames_shown: AtomicI64::new(0),
        seekable_start: AtomicI64::new(-1),
        seekable_end: AtomicI64::new(-1),
        duration_ms: AtomicI64::new(0),
        turn: AtomicU32::new(0),
        hdr: Mutex::new(None),
        default_audio: AtomicU32::new(u32::MAX),
        reported_size: Mutex::new((0, 0)),
        text: Mutex::new(Text { choice: -1, ..Text::default() }),
        audio_pending: AtomicBool::new(false),
        audio_wanted: AtomicU32::new(u32::MAX),
        report_tracks_lock: Mutex::new(()),
        effects: AudioEffects::new(),
        skipper: SilenceSkipper::new(),
        effect_in: AtomicBool::new(false),
        skip_seek: AtomicBool::new(false),
        rate_bits: AtomicU32::new(1f32.to_bits()),
        fast: AtomicBool::new(false),
        wake: (Mutex::new(Instant::now() + ACTIVE), Condvar::new()),
        reader_wake: Condvar::new(),
        stream: Mutex::new(None),
        variant_choice: AtomicI64::new(-1),
        reload_at: AtomicI64::new(-1),
        reload_play: AtomicBool::new(false),
        reload_resume: AtomicI64::new(-1),
        events_from: AtomicI64::new(-1),
        source: source.clone(),
        source_headers: header_list(headers),
        proxied: Mutex::new(Some(proxied)),
    });
    // (stage 17 V6a) An adaptive stream's manifest read once more, for its variants and events (a thread of its own).
    if let Some(format) = kompoz_media_engine::streaming::streaming_format_for(&source) {
        let weak = Arc::downgrade(&shared);
        let (source, request_headers) = (source.clone(), header_list(headers));
        let _ = std::thread::Builder::new().name("kompoz-media-manifest".into()).spawn(move || {
            let now =
                std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_millis() as i64);
            let read = kompoz_media_engine::http::fetch_text(&source, &request_headers)
                .and_then(|(text, url)| format.parse(&text, &url, now).map(|p| (p, url)));
            let Ok((p, url)) = read else { return };
            let Some(sh) = weak.upgrade() else { return };
            let videos: Vec<_> =
                p.tracks_of(TrackType::VIDEO).filter(|t| t.width > 0 && t.height > 0).cloned().collect();
            *lock(&sh.stream) = Some(StreamFacts { format, url, videos, events: p.events });
            sh.report_tracks();
        });
    }
    let notify: IMFMediaEngineNotify = Notify { session: Arc::downgrade(&shared) }.into();
    let made = (|| -> ::windows_core::Result<IMFMediaEngine> {
        // SAFETY: the engine's factory and attributes made and set before the engine is (each a plain call; the
        // attributes reference the manager and the callback).
        unsafe {
            let factory: IMFMediaEngineClassFactory =
                CoCreateInstance(&CLSID_MFMediaEngineClassFactory, None, CLSCTX_INPROC_SERVER)?;
            let mut attributes = None;
            MFCreateAttributes(&mut attributes, 4)?;
            let attributes = attributes.ok_or_else(|| ::windows_core::Error::from(HRESULT(-1)))?;
            attributes.SetUnknown(&MF_MEDIA_ENGINE_CALLBACK, &notify)?;
            // (stage 18) the session's media sources made by our extension: their types name the session, whose
            // mode KompozR's decoders follow
            if let Some(link) = &shared.link {
                attributes.SetUnknown(&MF_MEDIA_ENGINE_EXTENSION, &SessionExtension::of(link))?;
            }
            if let Some(d) = &device {
                attributes.SetUnknown(&MF_MEDIA_ENGINE_DXGI_MANAGER, &d.manager)?;
                attributes.SetUINT32(&MF_MEDIA_ENGINE_VIDEO_OUTPUT_FORMAT, DXGI_FORMAT_R8G8B8A8_UNORM.0 as u32)?;
            }
            // An audio player: the engine renders the audio streams only, a video stream is never decoded.
            let flags = if audio_only { MF_MEDIA_ENGINE_AUDIOONLY.0 as u32 } else { 0 };
            factory.CreateInstance(flags, &attributes)
        }
    })();
    let engine = match made {
        Ok(e) => e,
        Err(e) => {
            let listener = shared.listener.clone();
            return Err((listener, SessionErrorKind::Unknown, format!("no Media Foundation media engine ({e})")));
        }
    };
    // SAFETY: setters of the new engine (no source yet: nothing runs).
    unsafe {
        let _ = engine.SetAutoPlay(false);
        let _ = engine.SetLoop(false);
        let _ = engine.SetPreload(MF_MEDIA_ENGINE_PRELOAD_AUTOMATIC);
    }
    {
        let mut inner = lock(&shared.inner);
        inner.engine_ex = engine.cast::<IMFMediaEngineEx>().ok();
        // Our audio effect (loudness, equalizer, level, silences), before the source; optional: a source whose audio
        // can't go through it plays without it.
        if let Some(ex) = &inner.engine_ex {
            let effect = AudioEffect::transform(&shared.effects, shared.skipper.clone());
            // SAFETY: the new engine (no source yet), given a transform of ours it keeps a reference to.
            let inserted = unsafe { ex.InsertAudioEffect(&effect, true) };
            shared.effect_in.store(inserted.is_ok(), Ordering::Release);
            // (stage 18) Our video effect: HDR frames go to the session as Windows' decoder gave them (only KompozR
            // tone maps them; see `media_video_tap`); optional: a source whose picture can't go through it plays
            // without it (its HDR frames then as the engine converts them).
            if !audio_only && let Some(link) = &shared.link {
                let tap = VideoTap::transform(link.clone());
                // SAFETY: as above.
                let inserted = unsafe { ex.InsertVideoEffect(&tap, true) };
                media_log(|| format!("video effect inserted: {inserted:?}"));
            }
        }
        inner.engine = Some(engine.clone());
    }
    *lock(&shared.engine_ref) = Some(engine.clone());
    let render = std::thread::Builder::new().name("kompoz-media-render".into()).spawn({
        let shared = shared.clone();
        move || shared.render_loop()
    });
    let session = MfSession { shared: shared.clone(), render: Mutex::new(render.ok()) };
    let _ = std::thread::Builder::new().name("kompoz-media-subtitles".into()).spawn({
        let shared = shared.clone();
        move || shared.reader_loop()
    });
    let source = BSTR::from(url.as_str());
    // SAFETY: the engine under its lock; the BSTR lives through the call.
    let set = unsafe {
        let _inner = lock(&shared.inner);
        engine.SetSource(&source)
    };
    if let Err(e) = set {
        let hr = e.code().0;
        shared.fail(
            classify(MF_MEDIA_ENGINE_ERR_SRC_NOT_SUPPORTED.0, hr),
            format!("can't open the source (hr 0x{:08X})", hr as u32),
        );
    }
    media_log(|| format!("open {uri} audio_only={audio_only}"));
    Ok(session)
}

/// Windows' engine: Media Foundation's media engine for each session (an audio player's without a picture).
pub struct MfEngine {
    config: EngineConfig,
    /// (stage 18) KompozR's own video decoders registered in the process for its mode, from its first open on (none
    /// for an audio-only engine).
    decoders: std::cell::OnceCell<Option<Registration>>,
    /// (stage 18) KompozR's own sound decoders registered in the process for its mode, from its first open on.
    sound_decoders: std::cell::OnceCell<SoundRegistration>,
}

impl MfEngine {
    /// An engine whose sessions play without their picture when `audio_only`, KompozR's own video decoders where
    /// Windows has none ([`ExtensionRendererMode::ON`]).
    pub fn new(audio_only: bool) -> MfEngine {
        MfEngine::with_config(&EngineConfig { audio_only, ..EngineConfig::default() })
    }

    /// An engine for `config` (its `audio_only` and `extension_renderer_mode`).
    pub fn with_config(config: &EngineConfig) -> MfEngine {
        MfEngine { config: *config, decoders: std::cell::OnceCell::new(), sound_decoders: std::cell::OnceCell::new() }
    }

    /// KompozR's decoders registered as the engine's mode asks (Media Foundation started).
    fn register_decoders(&self) {
        self.decoders
            .get_or_init(|| (!self.config.audio_only).then(|| Registration::new(self.config.extension_renderer_mode)));
        self.sound_decoders.get_or_init(|| SoundRegistration::new(self.config.extension_renderer_mode));
    }

    /// (stage 18) KompozR's own engine for a file Media Foundation reads no picture of (IVF; Ogg where Windows has
    /// no Ogg source: the Web Media Extensions' — see [`own_container_of`]; an Ogg whose Theora KompozR's decoder
    /// decodes in the mode), its picture and its sound (an Ogg Vorbis, Opus or FLAC file without a picture too); none:
    /// Media Foundation's.
    fn own_engine_for(&self, uri: &str, headers: &BTreeMap<String, String>) -> Option<SoftwareEngine> {
        if self.config.extension_renderer_mode == ExtensionRendererMode::OFF {
            return None;
        }
        // (its sound too, on WASAPI's output)
        let uri = kompoz_media_engine::downloads::playable_uri(uri);
        own_container_of(&uri, headers, true, self.config.extension_renderer_mode).map(|()| {
            OWN_ENGINES.fetch_add(1, Ordering::Relaxed);
            SoftwareEngine::new(&self.config).with_sound_output(super::sound_output::opener())
        })
    }
}

/// (stage 18) Whether `uri` is a container Media Foundation reads no picture of and KompozR's engine plays: its
/// first bytes IVF's (`DKIF`), or Ogg's (`OggS`) Media Foundation can't read (Windows has no Ogg source without the
/// Web Media Extensions: a file's asked of the source resolver itself, an HTTP(S) Ogg of `MFGetSupportedMimeTypes`).
/// Files are sniffed; HTTP(S) URLs only when their path ends in an Ogg or IVF extension (a range request of their
/// first bytes), every other URL left to Media Foundation.
///
/// `engine`: whether the media engine plays it, not a source reader (a thumbnail's). The media engine reads Ogg
/// files the source resolver doesn't open (the Web Media Extensions' Ogg source, which a Windows 11 with them
/// installed gives the media engine alone): for the engine, an Ogg file the resolver refuses is Media Foundation's
/// still where its MIME types name Ogg.
///
/// An Ogg Media Foundation reads whose Theora KompozR's decoder decodes in `mode` (its identification header read
/// from the Ogg's first page) is KompozR's too: PREFER's every Theora, ON's the layouts Windows' Theora decoder (the
/// Web Media Extensions') gets wrong — 4:2:2 and 4:4:4, which it gives as 4:2:0
/// ([`media_decoder_pack::windows_decodes`]).
fn own_container_of(
    uri: &str,
    headers: &BTreeMap<String, String>,
    engine: bool,
    mode: ExtensionRendererMode,
) -> Option<()> {
    // (the Ogg's first pages: its streams' first packets, a Theora's identification header)
    const HEAD: usize = 4096;
    let mut head = Vec::new();
    let mut file = None;
    if let Some(path) = kompoz_media_engine::http::local_path(uri) {
        use std::io::Read;
        std::fs::File::open(&path).ok()?.take(HEAD as u64).read_to_end(&mut head).ok()?;
        file = Some(path);
    } else if uri.starts_with("http://") || uri.starts_with("https://") {
        let path = uri.split(['?', '#']).next().unwrap_or("").to_ascii_lowercase();
        if ![".ivf", ".ogv", ".ogg", ".oga", ".ogx", ".opus"].iter().any(|e| path.ends_with(e)) {
            return None;
        }
        let client = kompoz_media_engine::http::media_http()?;
        let headers: Vec<(String, String)> = headers.iter().map(|(k, v)| (k.clone(), v.clone())).collect();
        let r = client.get(uri, &headers, Some((0, Some(HEAD as u64 - 1)))).ok().filter(|r| r.ok())?;
        head = r.body;
        head.truncate(HEAD);
    } else {
        return None;
    }
    if head.len() < 4 || !media_decoder_pack::own_container(&head) {
        return None;
    }
    let ogg = head.starts_with(b"OggS");
    let read_by_media_foundation = ogg
        && match &file {
            Some(path) => {
                media_foundation_opens(path) || (engine && !super::sys::under_wine() && media_foundation_reads_ogg())
            }
            None => media_foundation_reads_ogg(),
        };
    if !read_by_media_foundation {
        return Some(());
    }
    use kompoz_media_engine::software_video::VideoCodec;
    let theora = media_decoder_pack::ogg_theora_layout(&head)?;
    let ours = mode
        .uses_ours(media_decoder_pack::windows_decodes(VideoCodec::Theora, Some(theora)), VideoCodec::Theora.decodes());
    if ours {
        media_log(|| format!("{uri}: its Theora ({:?}) decoded by KompozR's engine ({mode:?})", theora.chroma_shift));
    }
    ours.then_some(())
}

/// Whether Media Foundation's source resolver makes a media source of a file (the source shut down at once).
fn media_foundation_opens(path: &std::path::Path) -> bool {
    if media_foundation().is_err() {
        return false;
    }
    let url = ::windows_core::HSTRING::from(std::path::absolute(path).unwrap_or_else(|_| path.into()).as_os_str());
    // SAFETY: a resolver of its own; the source it makes shut down and released here.
    unsafe {
        let Ok(resolver) = MFCreateSourceResolver() else { return false };
        let mut kind = MF_OBJECT_INVALID;
        let mut object = None;
        let flags = (MF_RESOLUTION_MEDIASOURCE.0
            | MF_RESOLUTION_READ.0
            | MF_RESOLUTION_CONTENT_DOES_NOT_HAVE_TO_MATCH_EXTENSION_OR_MIME_TYPE.0) as u32;
        if resolver.CreateObjectFromURL(&url, flags, None, &mut kind, &mut object).is_err() {
            return false;
        }
        if let Some(source) = object.and_then(|o| o.cast::<IMFMediaSource>().ok()) {
            let _ = source.Shutdown();
        }
        true
    }
}

/// Whether Media Foundation's media engine reads Ogg here (the Web Media Extensions installed), asked once: the
/// engine itself, as a page's `<video>` asks it (`CanPlayType`), and Media Foundation's MIME types. (A Windows 11
/// with the extensions gives its Ogg source to the media engine alone: neither the source resolver nor
/// `MFGetSupportedMimeTypes` names Ogg there, and the engine plays it — seen on a real PC, stage 18.)
fn media_foundation_reads_ogg() -> bool {
    static READS: OnceLock<bool> = OnceLock::new();
    *READS.get_or_init(|| {
        let (engine, listed) = (media_engine_plays_ogg(), media_foundation_lists_ogg());
        media_log(|| {
            format!(
                "Media Foundation's media engine reads Ogg: {} (engine {engine}, MIME types {listed})",
                engine || listed
            )
        });
        engine || listed
    })
}

/// Whether a media engine of Media Foundation's says it plays an Ogg (`CanPlayType`: maybe or probably).
fn media_engine_plays_ogg() -> bool {
    if media_foundation().is_err() {
        return false;
    }
    // (a callback the engine requires: of no session, it tells nothing)
    let notify: IMFMediaEngineNotify = Notify { session: Weak::new() }.into();
    // SAFETY: an engine made for the question alone (no source, nothing runs), asked, then shut down.
    unsafe {
        let made = (|| -> ::windows_core::Result<IMFMediaEngine> {
            let factory: IMFMediaEngineClassFactory =
                CoCreateInstance(&CLSID_MFMediaEngineClassFactory, None, CLSCTX_INPROC_SERVER)?;
            let mut attributes = None;
            MFCreateAttributes(&mut attributes, 1)?;
            let attributes = attributes.ok_or_else(|| ::windows_core::Error::from(HRESULT(-1)))?;
            attributes.SetUnknown(&MF_MEDIA_ENGINE_CALLBACK, &notify)?;
            factory.CreateInstance(MF_MEDIA_ENGINE_AUDIOONLY.0 as u32, &attributes)
        })();
        let Ok(engine) = made else { return false };
        let plays = ["audio/ogg", "video/ogg", "audio/ogg; codecs=\"opus\"", "audio/ogg; codecs=\"vorbis\""]
            .iter()
            .any(|t| engine.CanPlayType(&BSTR::from(*t)).is_ok_and(|a| a != MF_MEDIA_ENGINE_CANPLAY_NOT_SUPPORTED));
        let _ = engine.Shutdown();
        plays
    }
}

/// Whether Media Foundation's MIME types name Ogg.
fn media_foundation_lists_ogg() -> bool {
    use ::windows::Win32::System::Com::StructuredStorage::PropVariantClear;
    // SAFETY: the MIME types' PROPVARIANT (a vector of wide strings, VT_VECTOR | VT_LPWSTR) read, then cleared.
    unsafe {
        let Ok(mut v) = MFGetSupportedMimeTypes() else { return false };
        let inner = &v.Anonymous.Anonymous;
        let mut found = false;
        if inner.vt.0 == (::windows::Win32::System::Variant::VT_VECTOR.0 | VT_LPWSTR.0) {
            let list = inner.Anonymous.calpwstr;
            for i in 0..list.cElems as usize {
                let mime = (*list.pElems.add(i)).to_string().unwrap_or_default().to_ascii_lowercase();
                found |= mime.contains("ogg");
            }
        }
        let _ = PropVariantClear(&mut v);
        found
    }
}

impl PlaybackEngine for MfEngine {
    fn open(
        &self,
        uri: &str,
        listener: SessionListener,
        headers: &BTreeMap<String, String>,
    ) -> Rc<dyn PlaybackSession> {
        if let Err(why) = media_foundation() {
            listener.on_error(SessionErrorKind::Unknown, format!("Media Foundation isn't available: {why}"));
            return Rc::new(FailedSession);
        }
        if let Some(own) = self.own_engine_for(uri, headers) {
            media_log(|| format!("{uri}: played by KompozR's own engine (a container Media Foundation doesn't read)"));
            return own.open(uri, listener, headers);
        }
        self.register_decoders();
        match open_session(uri, listener, headers, self.config.audio_only, self.config.extension_renderer_mode) {
            Ok(session) => Rc::new(session),
            Err((listener, kind, why)) => {
                listener.on_error(kind, why);
                Rc::new(FailedSession)
            }
        }
    }

    fn frame_decoder(&self) -> Option<FrameDecoder> {
        media_foundation().ok()?;
        self.register_decoders();
        let mode = self.config.extension_renderer_mode;
        let own = mode != ExtensionRendererMode::OFF;
        Some(Arc::new(move |uri: &str, position_ms: i64, headers: &BTreeMap<String, String>| {
            // (stage 18) IVF and Ogg Media Foundation doesn't read: KompozR's demuxer and decoder (files)
            let file = kompoz_media_engine::http::local_path(&kompoz_media_engine::downloads::playable_uri(uri));
            if own
                && let Some(path) = file.as_ref()
                && own_container_of(&path.display().to_string(), headers, false, mode).is_some()
            {
                let source = std::fs::File::open(path).ok()?;
                return kompoz_media_engine::software_video::decode_frame(Box::new(source), position_ms * 1000);
            }
            // (stage 18) A video KompozR's decoder decodes in this mode: its frame as the player shows it (its own
            // colours and layout, its dynamic HDR), not the source reader's RGB32 conversion.
            if own
                && let Some(path) = file.as_ref()
                && let Some(codec) = own_codec_of(path)
                && mode.uses_ours(media_decoder::system_decoder(codec) && windows_decodes_file(path), codec.decodes())
                && let Some(frame) = std::fs::File::open(path).ok().and_then(|source| {
                    kompoz_media_engine::software_video::decode_frame(Box::new(source), position_ms * 1000)
                })
            {
                return Some(frame);
            }
            decode_frame(uri, position_ms, headers)
        }))
    }
}

/// (stage 18) The codec of a file's video, where KompozR's demuxer reads the file (MP4, Matroska/WebM, IVF, Ogg).
fn own_codec_of(path: &std::path::Path) -> Option<kompoz_media_engine::software_video::VideoCodec> {
    let source = std::fs::File::open(path).ok()?;
    let demuxer = kompoz_media_engine::software_video::demux::VideoDemuxer::open(Box::new(source))?;
    demuxer.info().video.as_ref()?.codec
}

/// (stage 18) Whether Windows' own decoders decode a file's video right, its layout as its headers say (its first key
/// frame's, its `av1C`'s: no decoding; [`media_decoder_pack::windows_decodes`]); true where KompozR's demuxer doesn't
/// read the file, or says nothing of it.
fn windows_decodes_file(path: &std::path::Path) -> bool {
    file_stream(path).0
}

/// (stage 18) What a file's video stream is as its headers and container say (no decoding): whether Windows' own
/// decoders decode it right ([`windows_decodes_file`]), and its colours and whether it is luma alone, where its
/// headers are read here (AV1, VP8, VP9, Theora: the video effect takes Windows' decoders' frames of it so).
fn file_stream(path: &std::path::Path) -> (bool, Option<VideoFacts>) {
    use kompoz_media_engine::software_video::{
        CodedSource, SourceNext, demux::VideoDemuxer, stream_color, stream_layout,
    };
    let Some(mut demuxer) = std::fs::File::open(path).ok().and_then(|f| VideoDemuxer::open(Box::new(f))) else {
        return (true, None);
    };
    let Some(stream) = demuxer.info().video.clone() else { return (true, None) };
    let Some(codec) = stream.codec else { return (true, None) };
    let mut key = Vec::new();
    for _ in 0..64 {
        match demuxer.next() {
            SourceNext::Frame(f) if f.key => {
                key = f.data;
                break;
            }
            SourceNext::Frame(_) | SourceNext::Pending => continue,
            SourceNext::End => break,
        }
    }
    let layout = stream_layout(codec, &stream.config, &key);
    let facts = layout
        .zip(stream_color(codec, &stream.config, &key, &stream.hints, stream.height))
        .map(|(layout, color)| VideoFacts { color, monochrome: layout.monochrome });
    (media_decoder_pack::windows_decodes(codec, layout), facts)
}

/// The frame of `uri` containing `position_ms`, decoded by a source reader of its own (no engine, no texture),
/// turned as displayed: (stage 18) the decoder's own frame converted by KompozR, else (a decoder that gives none
/// without the reader's video processor) the reader's RGB32.
fn decode_frame(uri: &str, position_ms: i64, headers: &BTreeMap<String, String>) -> Option<VideoFrame> {
    decode_frame_as(uri, position_ms, headers, true).or_else(|| decode_frame_as(uri, position_ms, headers, false))
}

/// [`decode_frame`], the decoder's own format taken where `as_decoded` and the effect reads it.
fn decode_frame_as(
    uri: &str,
    position_ms: i64,
    headers: &BTreeMap<String, String>,
    as_decoded: bool,
) -> Option<VideoFrame> {
    media_foundation().ok()?;
    let (url, _, missing) = engine_url(uri);
    if missing {
        return None;
    }
    // (its proxy's port served while the frame is read)
    let proxied = media_proxy::uri_for(&url, &header_list(headers));
    let url = proxied.url.clone();
    // SAFETY: a source reader of its own, used and released here; the sample's buffer locked while read.
    unsafe {
        let mut attributes = None;
        MFCreateAttributes(&mut attributes, 1).ok()?;
        let attributes = attributes?;
        // Any decoder's output converted to RGB32.
        attributes.SetUINT32(&MF_SOURCE_READER_ENABLE_VIDEO_PROCESSING, 1).ok()?;
        let reader = MFCreateSourceReaderFromURL(&::windows_core::HSTRING::from(url.as_str()), &attributes).ok()?;
        let video = MF_SOURCE_READER_FIRST_VIDEO_STREAM.0 as u32;
        let _ = reader.SetStreamSelection(MF_SOURCE_READER_ALL_STREAMS.0 as u32, false);
        reader.SetStreamSelection(video, true).ok()?;
        let rotation =
            reader.GetNativeMediaType(video, 0).ok().and_then(|t| t.GetUINT32(&MF_MT_VIDEO_ROTATION).ok()).unwrap_or(0)
                % 360;
        // (stage 18) The decoder's frame as it is (HDR's 10-bit, SDR's in the decoder's own format), made RGB by
        // KompozR as the player shows it — HDR tone mapped for SDR, the source reader's RGB32 being its codes taken
        // as SDR, washed out; SDR in its stream's own colours, its visible part (Windows' video processor's
        // conversion is a few codes off, fills chroma from padding, takes 4:4:4 G, B, R planes as Y'CbCr...).
        let transfer = reader
            .GetNativeMediaType(video, 0)
            .ok()
            .and_then(|t| t.GetUINT32(&MF_MT_TRANSFER_FUNCTION).ok())
            .unwrap_or(0);
        let wanted = |subtype: &GUID| -> Option<()> {
            let t = MFCreateMediaType().ok()?;
            t.SetGUID(&MF_MT_MAJOR_TYPE, &MFMediaType_Video).ok()?;
            t.SetGUID(&MF_MT_SUBTYPE, subtype).ok()?;
            reader.SetCurrentMediaType(video, None, &t).ok()
        };
        let hdr = matches!(transfer, 15 | 16) && wanted(&MFVideoFormat_P010).is_some();
        let mut decoded = hdr;
        if !hdr {
            wanted(&MFVideoFormat_RGB32)?;
            // (the decoder now chosen: its own output format, where the effect reads it)
            let native = (as_decoded)
                .then(|| reader.cast::<IMFSourceReaderEx>().ok())
                .flatten()
                .and_then(|ex| {
                    let mut decoder = None;
                    ex.GetTransformForStream(video, 0, None, &mut decoder).ok()?;
                    decoder?.GetOutputCurrentType(0).ok()?.GetGUID(&MF_MT_SUBTYPE).ok()
                })
                .filter(|g| {
                    media_decoder_pack::DecodedFormat::of_fourcc(g.data1).is_some() && *g != MFVideoFormat_RGB32
                });
            decoded = native.is_some_and(|g| wanted(&g).is_some());
            media_log(|| {
                format!("thumbnail of {uri}: the decoder gives {:?}, taken: {decoded}", native.map(|g| g.data1))
            });
            if native.is_some() && !decoded {
                wanted(&MFVideoFormat_RGB32)?;
            }
        }
        let actual = reader.GetCurrentMediaType(video).ok()?;
        let size = actual.GetUINT64(&MF_MT_FRAME_SIZE).ok()?;
        let (w, h) = ((size >> 32) as usize, (size & 0xFFFF_FFFF) as usize);
        if w == 0 || h == 0 {
            return None;
        }
        let stride = actual.GetUINT32(&MF_MT_DEFAULT_STRIDE).map(|s| s as i32 as isize).unwrap_or((w * 4) as isize);
        // The pixels' shape (an anamorphic picture's are wider than high: the reader converts, it doesn't stretch),
        // the decoder's output's, else the stream's.
        let par = [
            actual.GetUINT64(&MF_MT_PIXEL_ASPECT_RATIO).ok(),
            reader.GetNativeMediaType(video, 0).ok().and_then(|t| t.GetUINT64(&MF_MT_PIXEL_ASPECT_RATIO).ok()),
        ]
        .into_iter()
        .flatten()
        .map(ratio)
        .find(|&r| r > 0.0)
        .unwrap_or(1.0);
        // 100 ns units. The frame containing the target is the last one starting at or before it.
        let target = position_ms.max(0) * 10_000;
        let _ = reader.SetCurrentPosition(&GUID::zeroed(), &i8_variant(target));
        let mut best = None;
        for _ in 0..1000 {
            let (mut flags, mut at) = (0u32, 0i64);
            let mut sample = None;
            if let Err(e) = reader.ReadSample(video, 0, None, Some(&mut flags), Some(&mut at), Some(&mut sample)) {
                media_log(|| format!("thumbnail of {uri}: {e} (the decoder's own format: {decoded})"));
                break;
            }
            if let Some(sample) = sample {
                if at > target {
                    if best.is_none() {
                        best = Some(sample);
                    }
                    break;
                }
                best = Some(sample);
            }
            if flags & MF_SOURCE_READERF_ENDOFSTREAM.0 as u32 != 0 {
                break;
            }
        }
        let best = best?;
        if decoded {
            let facts = kompoz_media_engine::http::local_path(&kompoz_media_engine::downloads::playable_uri(uri))
                .and_then(|path| file_stream(&path).1);
            let buffer = best.GetBufferByIndex(0).ok()?;
            let frame = media_video_tap::frame_of_type(&actual, facts.as_ref(), transfer, &buffer)?;
            let (fw, fh, rgba) = kompoz_graphics::video::cpu::to_rgba(&frame, Default::default())?;
            let (ow, oh, rgba) = turned(rgba, fw as usize, fh as usize, rotation);
            // (made at its display size: its pixels square)
            return Some(VideoFrame { width: ow as i32, height: oh as i32, rgba, pixel_aspect_ratio: 1.0 });
        }
        let buffer = best.ConvertToContiguousBuffer().ok()?;
        let (mut data, mut length) = (std::ptr::null_mut(), 0u32);
        buffer.Lock(&mut data, None, Some(&mut length)).ok()?;
        let abs = stride.unsigned_abs();
        let mut rgba = None;
        if !data.is_null() && abs >= w * 4 && abs * h <= length as usize {
            let bytes = std::slice::from_raw_parts(data, length as usize);
            let mut out = vec![0u8; w * h * 4];
            for y in 0..h {
                // A negative stride is a bottom-up image: its first row in memory is the last one.
                let row = if stride < 0 { h - 1 - y } else { y } * abs;
                for x in 0..w {
                    let (s, d) = (row + x * 4, (y * w + x) * 4);
                    out[d..d + 4].copy_from_slice(&[bytes[s + 2], bytes[s + 1], bytes[s], 255]);
                }
            }
            rgba = Some(out);
        }
        let _ = buffer.Unlock();
        let (ow, oh, rgba) = turned(rgba?, w, h, rotation);
        // (turned a quarter, its pixels are as much higher than wide)
        let pixel_aspect_ratio = if rotation % 180 == 90 { 1.0 / par } else { par };
        Some(VideoFrame { width: ow as i32, height: oh as i32, rgba, pixel_aspect_ratio })
    }
}

/// What a source reader reads of a source's first video and audio streams' native types.
#[derive(Clone, Debug, Default)]
struct SourceFacts {
    /// Clockwise degrees.
    rotation: u32,
    stored: Option<(u32, u32)>,
    fps: f32,
    channels: i32,
    sample_rate: i32,
}

/// A packed ratio (MF_MT_FRAME_RATE's numerator and denominator) as a number.
fn ratio(packed: u64) -> f32 {
    let (num, den) = ((packed >> 32) as u32, packed as u32);
    if den == 0 { 0.0 } else { num as f32 / den as f32 }
}

fn source_facts(url: &str) -> Option<SourceFacts> {
    // SAFETY: a source reader of its own, used and released here; getters of its streams' native types.
    unsafe {
        let reader = MFCreateSourceReaderFromURL(&::windows_core::HSTRING::from(url), None).ok()?;
        let mut facts = SourceFacts::default();
        if let Ok(video) = reader.GetNativeMediaType(MF_SOURCE_READER_FIRST_VIDEO_STREAM.0 as u32, 0) {
            facts.rotation = video.GetUINT32(&MF_MT_VIDEO_ROTATION).unwrap_or(0);
            facts.stored = video.GetUINT64(&MF_MT_FRAME_SIZE).ok().map(|s| ((s >> 32) as u32, s as u32));
            facts.fps = video.GetUINT64(&MF_MT_FRAME_RATE).map(ratio).unwrap_or(0.0);
        }
        if let Ok(audio) = reader.GetNativeMediaType(MF_SOURCE_READER_FIRST_AUDIO_STREAM.0 as u32, 0) {
            facts.channels = audio.GetUINT32(&MF_MT_AUDIO_NUM_CHANNELS).unwrap_or(0) as i32;
            facts.sample_rate = audio.GetUINT32(&MF_MT_AUDIO_SAMPLES_PER_SECOND).unwrap_or(0) as i32;
        }
        Some(facts)
    }
}

/// Windows' media engine, set as the platform starts (on the UI thread): Media Foundation's, every open failing with
/// an error saying so where it isn't installed; `KOMPOZ_MEDIA=0` turns playback off. The media modules fetch their
/// side files (subtitles) with the images' HTTP client.
pub fn install_media_engine() {
    set_media_http_client(Some(crate::image_loader::http_get));
    // (stage 17 V6a) The adaptive streams' formats (variants, events) and the downloads, fetched with WinHTTP.
    crate::media_streams::register_streaming_formats();
    crate::media_streams::install_desktop_downloads(Arc::new(crate::media_streams::WinHttp));
    set_playback_engine_factory(Some(Rc::new(move |config: &EngineConfig| {
        if std::env::var_os("KOMPOZ_MEDIA").is_some_and(|v| v == "0") {
            return Rc::new(UnavailableEngine::new("media playback was turned off (KOMPOZ_MEDIA=0)"))
                as Rc<dyn PlaybackEngine>;
        }
        Rc::new(MfEngine::with_config(config)) as Rc<dyn PlaybackEngine>
    })));
}

#[cfg(test)]
mod tests {
    use super::*;

    /// (stage 18) Never no picture: a session whose frames come from the link holds the frame shown while the link
    /// has none for a time of the engine's (a loop's flush, a frame on its way), shows the engine's once it has had
    /// none for `STARVED` (the decoder gave none, or stopped), and the link's again as soon as it has one.
    #[test]
    fn the_engines_frame_is_shown_when_the_link_has_none() {
        let (never, pushed) = (|_| false, |_| true);
        let mut wait = LinkWait::default();
        // (frames of the link's at the engine's times: nothing waited for)
        assert_eq!(wait.tick(true, never), (true, None));
        assert!(!wait.shown(0, true, false));
        // (the frame shown told again: not waited for)
        wait.shown(0, false, false);
        assert!(wait.waiting.is_none());
        // (a time the link has none for: held, the wait begun and carried on)
        wait.shown(400_000, false, true);
        let since = wait.waiting.unwrap().0;
        wait.shown(800_000, false, true);
        assert_eq!(wait.waiting, Some((since, 800_000)));
        assert_eq!(wait.tick(true, never), (true, None));
        // (STARVED without a frame of the link's: the engine's, at the last time waited for)
        wait.waiting = Some((Instant::now() - STARVED, 800_000));
        assert_eq!(wait.tick(true, never), (false, Some(800_000)));
        assert_eq!(wait.tick(true, never), (false, None));
        wait.shown(1_200_000, false, false);
        assert_eq!(wait.tick(true, never), (false, None));
        // (the link's frames again: shown, the fallback told ended)
        assert!(wait.shown(1_600_000, true, false));
        assert_eq!(wait.tick(true, never), (true, None));
        // (frames on their way — the link has had some since the wait began: a loop's flush): held on
        wait.shown(0, false, true);
        wait.waiting = Some((Instant::now() - STARVED, 0));
        assert_eq!(wait.tick(true, pushed), (true, None));
        // (the link no longer gives the session's frames: nothing waited for)
        assert_eq!(wait.tick(false, never), (false, None));
        assert!(wait.waiting.is_none() && !wait.fallback);
    }

    /// (stage 18) The engine's frames keep the video's shape in their buffers (TransferVideoFrame letterboxes): the
    /// layer's size where the shapes agree, else the video's shape — its own size between what fits in the layer and
    /// what covers it.
    #[test]
    fn engine_buffers_have_the_videos_shape() {
        // (Fit, Crop: the layer is the picture's shape, one to one; to a pixel)
        assert_eq!(engine_buffer((640, 360), (1920, 1080)), (640, 360));
        assert_eq!(engine_buffer((641, 360), (1920, 1080)), (641, 360));
        assert_eq!(engine_buffer((480, 360), (320, 240)), (480, 360));
        // (FillBounds: a 16:9 video in a 4:3 layer at its own size, scaled to the layer both ways)
        assert_eq!(engine_buffer((440, 330), (480, 270)), (480, 270));
        // (bigger than what covers the layer: that, only scaled down; smaller than what fits in it: that)
        assert_eq!(engine_buffer((440, 330), (1920, 1080)), (587, 330));
        assert_eq!(engine_buffer((440, 330), (160, 90)), (440, 248));
        assert_eq!(engine_buffer((360, 640), (1920, 1080)), (1138, 640));
        // (a small video in a square: what fits in it; a layer not laid out yet)
        assert_eq!(engine_buffer((400, 400), (320, 180)), (400, 225));
        assert_eq!(engine_buffer((0, 0), (320, 180)), (1, 1));
    }

    /// (stage 18) IVF goes to KompozR's engine, Ogg too where Media Foundation reads no Ogg, everything else (and a
    /// player whose mode is OFF) to Media Foundation.
    #[test]
    fn own_containers_are_sniffed() {
        let dir = std::env::temp_dir().join(format!("kompoz-own-containers-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let file = |name: &str, head: &[u8]| {
            let path = dir.join(name);
            std::fs::write(&path, head).unwrap();
            path.display().to_string()
        };
        let none = BTreeMap::new();
        let ivf = file("a.ivf", b"DKIF\0\0 \0VP90");
        let ogg = file("a.ogv", b"OggS\0\x02");
        let webm = file("a.webm", b"\x1aE\xdf\xa3");
        for engine in [true, false] {
            for mode in [ExtensionRendererMode::ON, ExtensionRendererMode::PREFER] {
                assert!(own_container_of(&ivf, &none, engine, mode).is_some());
                assert!(own_container_of(&webm, &none, engine, mode).is_none());
                let missing = dir.join("missing.ivf").display().to_string();
                assert!(own_container_of(&missing, &none, engine, mode).is_none());
            }
        }
        // (a source reader: where the resolver opens no Ogg; the media engine: where its MIME types name none
        // either — the Web Media Extensions' Ogg source is the media engine's alone on Windows 11)
        let resolved = media_foundation_opens(std::path::Path::new(&ogg));
        let on = ExtensionRendererMode::ON;
        assert_eq!(own_container_of(&ogg, &none, false, on).is_some(), !resolved);
        let engine_reads = resolved || (!crate::windows::sys::under_wine() && media_foundation_reads_ogg());
        assert_eq!(own_container_of(&ogg, &none, true, on).is_some(), !engine_reads);
        // (stage 18) an Ogg Media Foundation reads: its Theora KompozR's under PREFER, under ON where Windows' Theora
        // decoder gets the layout wrong (4:2:2, 4:4:4)
        let videos = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../kompoz-gpu/tests/video");
        for (name, windows) in [("theora-420", true), ("theora-422", false), ("theora-444", false)] {
            let path = videos.join(format!("{name}.ogv")).display().to_string();
            for (mode, ours) in [
                (ExtensionRendererMode::PREFER, true),
                (ExtensionRendererMode::ON, !windows),
                (ExtensionRendererMode::OFF, false),
            ] {
                let mf = media_foundation_opens(std::path::Path::new(&path)) || engine_reads;
                let want = !mf || ours;
                assert_eq!(own_container_of(&path, &none, true, mode).is_some(), want, "{name} {mode:?}");
            }
        }
        let off = EngineConfig { extension_renderer_mode: ExtensionRendererMode::OFF, ..EngineConfig::default() };
        assert!(MfEngine::with_config(&off).own_engine_for(&ivf, &none).is_none());
        assert!(MfEngine::new(false).own_engine_for(&ivf, &none).is_some());
        assert!(MfEngine::new(true).own_engine_for(&ivf, &none).is_some(), "audio only: its sound");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn errors_fall_in_their_kinds() {
        assert_eq!(classify(0, win32(ERROR_FILE_NOT_FOUND.0)), SessionErrorKind::Source);
        assert_eq!(classify(0, MF_E_UNSUPPORTED_BYTESTREAM_TYPE.0), SessionErrorKind::Source);
        assert_eq!(classify(0, MF_E_TOPO_CODEC_NOT_FOUND.0), SessionErrorKind::Codec);
        assert_eq!(classify(0, 0x8019_0194u32 as i32), SessionErrorKind::Source, "HTTP 404");
        assert_eq!(classify(0, 0x8007_2EFDu32 as i32), SessionErrorKind::Network, "connection refused");
        assert_eq!(classify(MF_MEDIA_ENGINE_ERR_NETWORK.0, 0), SessionErrorKind::Network);
        assert_eq!(classify(MF_MEDIA_ENGINE_ERR_DECODE.0, 0), SessionErrorKind::Codec);
        assert_eq!(classify(0, 0), SessionErrorKind::Unknown);
    }

    #[test]
    fn pictures_turn_clockwise() {
        // A 2 × 1 picture (red, blue) turned a quarter clockwise: 1 × 2, red on top.
        let rgba = vec![255, 0, 0, 255, 0, 0, 255, 255];
        assert_eq!(turned(rgba.clone(), 2, 1, 90), (1, 2, rgba.clone()));
        assert_eq!(turned(rgba.clone(), 2, 1, 270), (1, 2, vec![0, 0, 255, 255, 255, 0, 0, 255]));
        assert_eq!(turned(rgba.clone(), 2, 1, 180), (2, 1, vec![0, 0, 255, 255, 255, 0, 0, 255]));
        assert_eq!(turned(rgba.clone(), 2, 1, 0), (2, 1, rgba));
    }

    #[test]
    fn paths_become_file_urls() {
        let (url, is_file, _) = engine_url("C:\\Videos\\a b.mp4");
        assert!(is_file);
        assert!(url.starts_with("file:///") && url.ends_with("/Videos/a%20b.mp4"), "{url}");
        assert_eq!(engine_url("https://e.org/v.m3u8").0, "https://e.org/v.m3u8");
        assert_eq!(mime_for("https://e.org/a.MKV?x=1"), Some("video/x-matroska"));
        assert_eq!(percent_decode("a%20b%C3%BC"), "a bü");
    }
}
