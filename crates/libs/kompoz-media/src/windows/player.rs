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
//! instead: a video effect of ours in the engine ([`super::video_tap`]) keeps each as decoded (P010 / P016), and
//! the session shows it by its time — the engine's conversion tone maps HDR to the display Windows shows, and only
//! KompozR's renderer should.
//!
//! The engine's own events (`IMFMediaEngineNotify`, on Media Foundation's worker threads) only read and report:
//! every engine command runs under the session's lock, from the UI thread or the render thread, never inside a
//! notification. Every report goes through the listener while the session's report lock is held and the session
//! isn't released; `release` sets that under the lock, stops the render thread and shuts the engine down, so nothing
//! is reported once it returns.
//!
//! Pitfalls of the engine handled here: `Play()` puts the rate back to the
//! default one, so both the default and the current rate are set; the engine loops by seeking back to 0, a seek none
//! of ours asked for (reported as a loop); some sources never answer a seek with SEEKED (a seek the engine is no
//! longer working on is over); the engine's approximate seek mode lands where it was asked, not on a key frame, so a
//! seek to the closest key frame finds that key frame itself (a source reader's compressed samples, read by the
//! render thread) and seeks there exactly — approximately only where no key frame can be found.
//!
//! Tracks: the picture (one video track: the engine adapts an adaptive stream's variants by itself), the audio
//! streams ("a:<stream>"), and the media's own subtitle tracks ("t:<n>": Matroska's SubRip, SSA and WebVTT, MP4's
//! timed text and WebVTT), read from the container by [`crate::text`] on a thread of the session's own — the
//! tracks at once, the cues once a text track is chosen — and reported as the position reaches them: Media
//! Foundation's sources don't list subtitle streams (its media engine's IMFTimedText proved unreliable to Nucleus).
//! The same read gives the audio tracks' names and the file's default one: Media Foundation's MPEG-4 source reads a
//! name one character too long and starts the last audio track, so the default (else the first) is the stream
//! wanted from the start, and the names are the container's. An audio stream asked for is switched to as playback
//! starts, or while playing once the asks settle (see `audio_wanted`).
//! HTTP headers go through a loopback proxy ([`super::proxy`]): Media Foundation's network source sends none
//! of an app's. Thumbnails come from a source reader of their own.
//!
//! The audio goes through an effect of ours ([`super::effect`], inserted in every engine as Nucleus's is): the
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

use super::decoder::{self, Registration, SessionExtension, SessionLink};
use super::decoder_pack;
use super::effect::AudioEffect;
use super::proxy;
use super::sound_decoder::{self, SoundRegistration};
use super::video_tap::{self, VideoFacts, VideoTap};
use crate::text;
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
use ::windows::Win32::System::Com::{CLSCTX_INPROC_SERVER, CoCreateInstance};
use ::windows::Win32::System::Variant::{VT_CLSID, VT_I8, VT_LPWSTR, VT_UI4, VT_UI8};
use ::windows_core::{BSTR, GUID, HRESULT, Interface, implement};
use kompoz_gpu::device::{ExternalTarget, Format as GpuFormat};
use kompoz_gpu::{HdrEncoding, VideoTarget};
use kompoz_media_engine::audio::{AudioEffects, AudioTap, SKIP_FAST_RATE, SilenceSkipper};
use kompoz_media_engine::engine::{
    EngineConfig, FailedSession, FrameDecoder, MediaInfo, PlaybackEngine, PlaybackSession, SessionErrorKind,
    SessionListener, UnavailableEngine, VideoFrame, VideoOutput, set_media_http_client,
    set_platform_playback_engine_factory,
};
use kompoz_media_engine::software_video::SoftwareEngine;
use kompoz_media_engine::{
    ColorPrimaries, ColorRange, ColorTransfer, GpuVideoFrame, HdrMetadata, PlaneLayout, VideoBuffer, VideoColor,
    VideoPixelFormat,
};
use kompoz_media_engine::{EqualizerBand, ExtensionRendererMode, MediaTrack, PlaybackStats, SeekMode, TrackType};
use kompoz_video::layer::{LayerDraw, VideoLayerRenderer};
use std::collections::BTreeMap;
use std::ops::RangeInclusive;
use std::rc::Rc;
use std::sync::atomic::{AtomicBool, AtomicI64, AtomicU32, Ordering};
use std::sync::{Arc, Condvar, Mutex, MutexGuard, OnceLock, Weak};
use std::time::{Duration, Instant};

mod notify;
mod session;
mod shared;
mod targets;

use session::*;
use shared::*;
use targets::*;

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
/// An audio stream switch (`ApplyStreamSelections`, which reconfigures the engine's pipeline on its own threads) is
/// taken as landed once this long has passed, the engine isn't seeking and — playing — its position has moved on;
/// whatever it says, after [`SWITCH_LIMIT`]. The source isn't opened again (a variant chosen) before.
const SWITCH_SETTLE: Duration = Duration::from_millis(500);
const SWITCH_LIMIT: Duration = Duration::from_secs(4);
/// A source opened again (a variant chosen) plays on once its position is this far past where it was taken back.
const RELOAD_PLAYED_ON_MS: i64 = 100;
/// How long a release waits for the render thread to end, and for the engine to shut down (before and after the
/// session's media sources are shut down to free a session stuck on them): a release returns whatever the engine
/// does.
const RELEASE_WAIT: Duration = Duration::from_secs(3);
const TICK: Duration = Duration::from_millis(4);
const IDLE_TICK: Duration = Duration::from_millis(50);
const ACTIVE: Duration = Duration::from_secs(1);

pub(super) fn media_log(what: impl FnOnce() -> String) {
    static ON: OnceLock<bool> = OnceLock::new();
    if *ON.get_or_init(|| std::env::var_os("KOMPOZ_MEDIA_TRACE").is_some_and(|v| v == "1")) {
        kompoz_platform_sys::system::log(&format!("kompoz: media: {}", what()));
    }
}

// ---- Media Foundation, started once (kompoz-platform-sys's: the camera's too) ----

pub(super) use kompoz_platform_sys::windows::media_foundation::media_foundation;

/// (stage 18) How many times KompozR's video decoder transform (AV1, VP9, VP8) took a stream to decode in this
/// process: which decoder played, for tests and diagnostics (as Linux's `kompoz_decoders_opened`).
pub fn kompoz_decoders_opened() -> u64 {
    decoder::OPENED.load(Ordering::Relaxed)
}

/// (stage 18) How many times KompozR's sound decoder transform (Opus, Vorbis, FLAC, MPEG audio) took a stream to
/// decode in this process.
pub fn kompoz_sound_decoders_opened() -> u64 {
    super::sound_decoder::OPENED.load(Ordering::Relaxed)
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
pub(super) fn with_variant<T>(
    v: ::windows_core::Result<PROPVARIANT>,
    read: impl FnOnce(&PROPVARIANT) -> Option<T>,
) -> Option<T> {
    let mut v = v.ok()?;
    let out = read(&v);
    // SAFETY: a variant the call gave us, cleared once.
    let _ = unsafe { PropVariantClear(&mut v) };
    out
}

pub(super) fn variant_u64(v: &PROPVARIANT) -> Option<u64> {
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

pub(super) fn i8_variant(value: i64) -> PROPVARIANT {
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
    let subtype = decoder::public_subtype(subtype);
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
pub(super) fn engine_url(uri: &str) -> (String, bool, bool) {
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
    audio: Vec<text::AudioTrack>,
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
    /// The answer being read (the core HTTP layer's, through WinHTTP) and the position its body is at.
    open: Option<(kompoz_net::windows::http::Response, u64)>,
}

impl std::io::Read for HttpSource {
    fn read(&mut self, buffer: &mut [u8]) -> std::io::Result<usize> {
        let failed = |e: kompoz_net::http::HttpError| std::io::Error::other(e.to_string());
        loop {
            let pos = self.pos;
            if matches!(&self.open, Some((_, at)) if *at > pos || pos - *at > HTTP_SKIP) {
                self.open = None;
            }
            if self.open.is_none() {
                let headers = vec![
                    ("Range".to_string(), format!("bytes={}-", self.pos)),
                    ("Accept-Encoding".to_string(), "identity".to_string()),
                ];
                let mut request = kompoz_net::http::HttpRequest::get(&self.url);
                request.headers = &headers;
                request.https_only = false;
                request.connect_timeout = Some(Duration::from_secs(15));
                request.socket_timeout = Some(Duration::from_secs(20));
                let request = kompoz_net::windows::http::open(request).map_err(failed)?;
                let at = match request.head.status {
                    206 => self.pos,
                    200 => 0,
                    416 => return Ok(0),
                    status => return Err(std::io::Error::other(format!("HTTP {status}"))),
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

// ---- Sessions: their state (their behaviour is in player/) ----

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
    /// An audio stream switch in flight: since when, and the position then ([`SWITCH_SETTLE`]).
    switch_since: Option<(Instant, i64)>,
    /// A variant chosen while an audio stream switch was in flight (its index, and its URL served): the source is
    /// opened again once the switch has landed ([`Shared::reloading`] meanwhile).
    reload_queued: Option<(i64, proxy::Proxied)>,
    /// When the source opened again was taken back where it was (`Shared::reload_landing`).
    landing_since: Instant,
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

/// (stage 18) A shared texture of the engine's device the layers' renderer draws frames into.
struct OwnTarget {
    texture: ID3D11Texture2D,
    handle: ::windows::Win32::Foundation::HANDLE,
    shape: (u32, u32, bool),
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
    color: crate::color::MediaColor,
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
    /// The container's audio tracks are known and their default not chosen yet (chosen as the engine gets ready, or
    /// by the render thread when they come after; the tracks are reported after).
    audio_pending: AtomicBool,
    /// The audio stream asked for and not switched to yet (`u32::MAX`: none). Media Foundation's switch reconfigures
    /// the engine for seconds, and a paused engine whose streams were reselected leaves its next seek unfinished
    /// until it plays: the stream is switched to as playback starts, or while playing once the asks have settled
    /// and no seek is in flight (a choice taken back meanwhile costs nothing); never while the source is being opened
    /// again (a variant chosen) and can't play yet. It is reported as selected from the ask on (nothing is heard of
    /// it before).
    audio_wanted: AtomicU32,
    /// The audio track the app chose (`None`: the source's own default), as it is told apart from the others: kept
    /// through a source opened again (a variant chosen), whose streams may be numbered otherwise, and switched to
    /// there once it plays on (Media3's selection, applied after its reload).
    audio_choice: Mutex<Option<AudioChoice>>,
    /// The audio tracks last reported (their streams and languages, in order): what the app's `a:` ids name.
    reported_audio: Mutex<Vec<(u32, Option<String>)>>,
    /// One track report at a time: the last delivered is the last read (the first, with ready, ahead of it).
    report_tracks_lock: Mutex<()>,
    /// The engine said its tracks changed (`MF_MEDIA_ENGINE_EVENT_TRACKSCHANGE`): reported by the render thread.
    tracks_changed: AtomicBool,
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
    /// The render thread has ended (a release waits for it, at most [`RELEASE_WAIT`]).
    render_ended: Ended,
    /// (stage 17 V6a) An adaptive stream's manifest as kompoz-media-engine's formats read it (the engine plays it
    /// itself but tells none of its variants): its video variants are the `v:` tracks, its events (DASH's) delivered
    /// as playback crosses them.
    stream: Mutex<Option<StreamFacts>>,
    /// The variant chosen (an index among the video tracks), -1: the engine's own choice.
    variant_choice: AtomicI64,
    /// The source is being opened again (a variant chosen: the manifest served with it alone): the position to go
    /// back to once it can play, -1 for none (played on then if the session is playing).
    reload_at: AtomicI64,
    /// A variant chosen waits for an audio switch in flight to land before the source is opened again.
    reload_waiting: AtomicBool,
    /// The position to go back to, for the render thread (the notification that tells it can't command the engine).
    reload_resume: AtomicI64,
    /// The source opened again has been taken back to this position and isn't playing on from it yet (paused: its
    /// seek hasn't landed yet), -1 for none: no audio switch meanwhile — Media3's track selection during a reload
    /// is applied once it is over ([`Shared::reloading`]); at most [`SWITCH_LIMIT`].
    reload_landing: AtomicI64,
    events_from: AtomicI64,
    /// The source as opened (a stored download's place, else the item's URI) and its headers.
    source: String,
    source_headers: Vec<(String, String)>,
    /// The source's URL through the header proxy (its port served while this is kept), until the session is released.
    proxied: Mutex<Option<proxy::Proxied>>,
}

/// An audio track as the app chose it: its language, and its place among the audio streams.
#[derive(Clone, Debug, PartialEq)]
struct AudioChoice {
    language: Option<String>,
    ordinal: usize,
}

impl AudioChoice {
    /// The stream it is among `streams` (each with its language, in order): the one of its language where exactly
    /// one has it, else the one at its place.
    fn among(&self, streams: &[(u32, Option<String>)]) -> Option<u32> {
        let same: Vec<u32> = match &self.language {
            Some(l) => streams.iter().filter(|(_, sl)| sl.as_ref() == Some(l)).map(|&(i, _)| i).collect(),
            None => Vec::new(),
        };
        match same[..] {
            [one] => Some(one),
            _ => streams.get(self.ordinal).map(|&(i, _)| i),
        }
    }
}

/// What an adaptive stream's manifest tells that the engine doesn't.
struct StreamFacts {
    format: std::sync::Arc<dyn kompoz_media_engine::streaming::StreamingFormat>,
    /// The manifest's URL after redirects (what its variants were resolved against).
    url: String,
    videos: Vec<kompoz_media_engine::streaming::StreamTrack>,
    events: Vec<kompoz_media_engine::TimedMetadata>,
}

#[implement(IMFMediaEngineNotify)]
struct Notify {
    session: Weak<Shared>,
}

struct MfSession {
    shared: Arc<Shared>,
    render: Mutex<Option<std::thread::JoinHandle<()>>>,
}

/// A thread's end, waited for with a time limit (a thread can't be joined so).
#[derive(Default)]
struct Ended {
    done: Mutex<bool>,
    told: Condvar,
}

impl Ended {
    fn set(&self) {
        *lock(&self.done) = true;
        self.told.notify_all();
    }

    /// Whether it ended within `limit`.
    fn wait(&self, limit: Duration) -> bool {
        let done = lock(&self.done);
        let (done, _) = self.told.wait_timeout_while(done, limit, |d| !*d).unwrap_or_else(|e| e.into_inner());
        *done
    }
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
            SoftwareEngine::new(&self.config).with_sound_output(crate::sound_output::opener())
        })
    }
}

/// (stage 18) Whether `uri` is a container Media Foundation reads no picture of and KompozR's engine plays: its
/// first bytes IVF's (`DKIF`), or Ogg's (`OggS`) Media Foundation can't read (Windows has no Ogg source without the
/// Web Media Extensions: a file's asked of the source resolver itself, an HTTP(S) Ogg of `MFGetSupportedMimeTypes`).
/// Files are sniffed; HTTP(S) URLs only when their path ends in an Ogg or IVF extension (a range request of their
/// first bytes), every other URL left to Media Foundation. (stage 21) The sound files Media Foundation reads none of
/// — AIFF, CAF, WavPack, Monkey's Audio, DSF, DSDIFF
/// ([`sound_container`](kompoz_media_engine::software_video::demux::sound_container)) — are KompozR's engine's too.
///
/// `engine`: whether the media engine plays it, not a source reader (a thumbnail's). The media engine reads Ogg
/// files the source resolver doesn't open (the Web Media Extensions' Ogg source, which a Windows 11 with them
/// installed gives the media engine alone): for the engine, an Ogg file the resolver refuses is Media Foundation's
/// still where its MIME types name Ogg.
///
/// An Ogg Media Foundation reads whose Theora KompozR's decoder decodes in `mode` (its identification header read
/// from the Ogg's first page) is KompozR's too: PREFER's every Theora, ON's the layouts Windows' Theora decoder (the
/// Web Media Extensions') gets wrong — 4:2:2 and 4:4:4, which it gives as 4:2:0
/// ([`decoder_pack::windows_decodes`]).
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
        let own = [".ivf", ".ogv", ".ogg", ".oga", ".ogx", ".opus"];
        let sound = [".aif", ".aiff", ".aifc", ".caf", ".wv", ".ape", ".dsf", ".dff"];
        if !own.iter().chain(&sound).any(|e| path.ends_with(e)) {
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
    // (stage 21) the sound files: by their first bytes, or (a Monkey's Audio file's ID3v2 tag before them) the
    // extension
    let extension = uri.split(['?', '#']).next().unwrap_or("").rsplit_once('.').map_or("", |(_, e)| e);
    let extension = if extension.contains(['/', '\\']) { "" } else { extension };
    if kompoz_media_engine::software_video::demux::sound_container(&head, extension).is_some() {
        return Some(());
    }
    if head.len() < 4 || !decoder_pack::own_container(&head) {
        return None;
    }
    let ogg = head.starts_with(b"OggS");
    let read_by_media_foundation = ogg
        && match &file {
            Some(path) => {
                media_foundation_opens(path)
                    || (engine && !kompoz_platform_sys::windows::sys::under_wine() && media_foundation_reads_ogg())
            }
            None => media_foundation_reads_ogg(),
        };
    if !read_by_media_foundation {
        return Some(());
    }
    use kompoz_media_engine::software_video::VideoCodec;
    let theora = decoder_pack::ogg_theora_layout(&head)?;
    let ours =
        mode.uses_ours(decoder_pack::windows_decodes(VideoCodec::Theora, Some(theora)), VideoCodec::Theora.decodes());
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
        Some(Arc::new(move |uri: &str, position_ms: i64, seek: SeekMode, headers: &BTreeMap<String, String>| {
            let position_ms = position_ms.max(0);
            // (stage 18) IVF and Ogg Media Foundation doesn't read: KompozR's demuxer and decoder (files)
            let file = kompoz_media_engine::http::local_path(&kompoz_media_engine::downloads::playable_uri(uri));
            if own
                && let Some(path) = file.as_ref()
                && own_container_of(&path.display().to_string(), headers, false, mode).is_some()
            {
                let source = std::fs::File::open(path).ok()?;
                return kompoz_media_engine::software_video::decode_frame(Box::new(source), position_ms * 1000, seek);
            }
            // (stage 18) A video KompozR's decoder decodes in this mode: its frame as the player shows it (its own
            // colours and layout, its dynamic HDR), not the source reader's RGB32 conversion.
            if own
                && let Some(path) = file.as_ref()
                && let Some(codec) = own_codec_of(path)
                && mode.uses_ours(decoder::system_decoder(codec) && windows_decodes_file(path), codec.decodes())
                && let Some(frame) = std::fs::File::open(path).ok().and_then(|source| {
                    kompoz_media_engine::software_video::decode_frame(Box::new(source), position_ms * 1000, seek)
                })
            {
                return Some(frame);
            }
            decode_frame(uri, position_ms, seek, headers)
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
/// frame's, its `av1C`'s: no decoding; [`decoder_pack::windows_decodes`]); true where KompozR's demuxer doesn't
/// read the file, or says nothing of it.
fn windows_decodes_file(path: &std::path::Path) -> bool {
    file_stream(path).0
}

/// (stage 18) What a file's video stream is as its headers and container say (no decoding): whether Windows' own
/// decoders decode it right ([`windows_decodes_file`]), and its colours and whether it is luma alone, where its
/// headers are read here (AV1, VP8, VP9, Theora: the video effect takes Windows' decoders' frames of it so).
pub(super) fn file_stream(path: &std::path::Path) -> (bool, Option<VideoFacts>) {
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
    (decoder_pack::windows_decodes(codec, layout), facts)
}

/// The frame of `uri` containing `position_ms`, or (stage 20, [`SeekMode::CLOSEST_SYNC`]) its key frame nearest it
/// (found by a reader of the compressed samples, as a player's key-frame seeks find it: [`nearest_key_frame`]),
/// decoded by a source reader of its own (no engine, no texture), turned as displayed: (stage 18) the decoder's own
/// frame converted by KompozR, else (a decoder that gives none without the reader's video processor) the reader's
/// RGB32.
fn decode_frame(uri: &str, position_ms: i64, seek: SeekMode, headers: &BTreeMap<String, String>) -> Option<VideoFrame> {
    media_foundation().ok()?;
    let (url, _, missing) = engine_url(uri);
    if missing {
        return None;
    }
    // (its proxy's port served while the frame is read)
    let proxied = proxy::uri_for(&url, &header_list(headers));
    let url = proxied.url.as_str();
    // 100 ns units.
    let mut target = position_ms.max(0) * 10_000;
    if seek == SeekMode::CLOSEST_SYNC {
        // SAFETY: a source reader of its own, its first video stream read in its native (compressed) type, released
        // here.
        let key = unsafe {
            MFCreateSourceReaderFromURL(&::windows_core::HSTRING::from(url), None).ok().and_then(|reader| {
                let _ = reader.SetStreamSelection(MF_SOURCE_READER_ALL_STREAMS.0 as u32, false);
                reader.SetStreamSelection(MF_SOURCE_READER_FIRST_VIDEO_STREAM.0 as u32, true).ok()?;
                nearest_key_frame(&reader, target)
            })
        };
        target = key.unwrap_or(target);
    }
    decode_frame_as(uri, url, target, true).or_else(|| decode_frame_as(uri, url, target, false))
}

/// The key frame of a source reader's first video stream nearest `target` (its start; both in 100 ns units): the
/// reader (reading compressed samples) is moved to the target — a source starts reading at the key frame at or
/// before it — and read on to the first key frame after it; the one before on a tie. None where it can't be read so.
///
/// Media Foundation's own approximate seek mode can't stand in for this: the position it lands on is the target
/// itself, wherever decoding started.
pub(super) fn nearest_key_frame(reader: &IMFSourceReader, target: i64) -> Option<i64> {
    let video = MF_SOURCE_READER_FIRST_VIDEO_STREAM.0 as u32;
    let (mut before, mut after) = (None, None);
    // SAFETY: the caller's reader, used by this thread alone meanwhile; the out values written; each sample's
    // attribute read.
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
    media_log(|| format!("key frames around {target}: {before:?}, {after:?} (100 ns)"));
    match (before, after) {
        (Some(b), Some(a)) => Some(if target - b <= a - target { b } else { a }),
        (b, a) => b.or(a),
    }
}

/// [`decode_frame`] at `target` (100 ns) of `uri` read at `url`, the decoder's own format taken where `as_decoded`
/// and the effect reads it.
fn decode_frame_as(uri: &str, url: &str, target: i64, as_decoded: bool) -> Option<VideoFrame> {
    // SAFETY: a source reader of its own, used and released here; the sample's buffer locked while read.
    unsafe {
        let mut attributes = None;
        MFCreateAttributes(&mut attributes, 1).ok()?;
        let attributes = attributes?;
        // Any decoder's output converted to RGB32.
        attributes.SetUINT32(&MF_SOURCE_READER_ENABLE_VIDEO_PROCESSING, 1).ok()?;
        let reader = MFCreateSourceReaderFromURL(&::windows_core::HSTRING::from(url), &attributes).ok()?;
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
                .filter(|g| decoder_pack::DecodedFormat::of_fourcc(g.data1).is_some() && *g != MFVideoFormat_RGB32);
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
        // The frame containing the target is the last one starting at or before it (one starting at it: that one,
        // nothing more decoded — a key frame's own time).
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
                if at > target && best.is_some() {
                    break;
                }
                let reached = at >= target;
                best = Some(sample);
                if reached {
                    break;
                }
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
            let frame = video_tap::frame_of_type(&actual, facts.as_ref(), transfer, &buffer)?;
            let (fw, fh, rgba) = kompoz_video::cpu::to_rgba(&frame, Default::default())?;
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
pub(super) fn ratio(packed: u64) -> f32 {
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

/// Windows' media engine, set as the platform starts (the process's, every thread's): Media Foundation's, every open failing with
/// an error saying so where it isn't installed; `KOMPOZ_MEDIA=0` turns playback off. The media modules fetch their
/// side files (subtitles) with the images' HTTP client.
pub fn install_media_engine() {
    set_media_http_client(Some(kompoz_net::http::http_get));
    // (stage 17 V6a) The downloads, fetched with WinHTTP (the adaptive streams' formats — variants, events — are
    // their libraries', registered as they are linked).
    crate::downloads::install_desktop_downloads(Arc::new(crate::downloads::PlatformHttp));
    set_platform_playback_engine_factory(Some(Arc::new(move |config: &EngineConfig| {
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

    /// An audio track chosen is found again among a source opened again: by its language where exactly one stream
    /// has it (numbered otherwise there), else at its place.
    #[test]
    fn an_audio_choice_is_found_again_in_a_source_opened_again() {
        let fr = |ordinal| AudioChoice { language: Some("fr".into()), ordinal };
        let streams = [(1, Some("en".to_string())), (2, Some("fr".to_string()))];
        assert_eq!(fr(1).among(&streams), Some(2));
        let renumbered = [(3, Some("fr".to_string())), (4, Some("en".to_string()))];
        assert_eq!(fr(1).among(&renumbered), Some(3), "its language, wherever it is");
        let unnamed = [(1, None), (2, None)];
        assert_eq!(fr(1).among(&unnamed), Some(2), "its place where none is named");
        let twice = [(1, Some("fr".to_string())), (2, Some("fr".to_string()))];
        assert_eq!(fr(1).among(&twice), Some(2), "its place where its language is twice");
        assert_eq!(AudioChoice { language: None, ordinal: 0 }.among(&streams), Some(1));
        assert_eq!(fr(2).among(&unnamed), None, "none where it has no place");
    }

    /// A thread's end is waited for at most the time given: told, at once; not told, not past it.
    #[test]
    fn a_threads_end_is_waited_for_with_a_limit() {
        let ended = Arc::new(Ended::default());
        let t = Instant::now();
        assert!(!ended.wait(Duration::from_millis(50)));
        assert!(t.elapsed() >= Duration::from_millis(50));
        let told = ended.clone();
        let thread = std::thread::spawn(move || told.set());
        assert!(ended.wait(Duration::from_secs(10)));
        thread.join().unwrap();
        assert!(ended.wait(Duration::ZERO), "told stays told");
    }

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
        // (stage 21)
        let wv = file("a.wv", b"wvpk\x20\0\0\0\x10\x04\0\0\0\0\0\0");
        let ape = file("a.ape", b"ID3\x04\0\0\0\0\0\x10");
        let aiff = file("a.aiff", b"FORM\0\0\0\x20AIFFCOMM");
        for engine in [true, false] {
            for mode in [ExtensionRendererMode::ON, ExtensionRendererMode::PREFER] {
                assert!(own_container_of(&ivf, &none, engine, mode).is_some());
                for sound in [&wv, &ape, &aiff] {
                    assert!(own_container_of(sound, &none, engine, mode).is_some(), "{sound}");
                }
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
        let engine_reads =
            resolved || (!kompoz_platform_sys::windows::sys::under_wine() && media_foundation_reads_ogg());
        assert_eq!(own_container_of(&ogg, &none, true, on).is_some(), !engine_reads);
        // (stage 18) an Ogg Media Foundation reads: its Theora KompozR's under PREFER, under ON where Windows' Theora
        // decoder gets the layout wrong (4:2:2, 4:4:4)
        let videos = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../kompoz-video/tests/video");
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
