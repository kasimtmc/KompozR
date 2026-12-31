//! Windows' output: WASAPI's shared-mode stream on the default render endpoint (stage 21: or the one chosen,
//! [`OutputConfig::device`]: an endpoint id), event-driven, on a thread of its own filling the endpoint's buffer from
//! the render (which never waits: it gives silence when it has nothing). WASAPI converts the stream's rate and float
//! samples to the endpoint's mix format (`AUTOCONVERTPCM`); one or two channels. The buffer asked for is twice the
//! performance mode's device buffer ([`OutputConfig::device_buffer_ms`]). The stream's category follows its usage and
//! content type ([`OutputConfig::windows_category`]: `IAudioClient2::SetClientProperties`); its session's display
//! name (the volume mixer's) is the output's name. The endpoint going (unplugged), or the default changing while the
//! output plays to the default, is told as the output lost: its user opens the new default.
//!
//! (stage 21) An exclusive output ([`OutputConfig::exclusive`], bit-perfect's) is an exclusive-mode stream of the
//! stream's own rate and bit depth (16 or 24 bits packed, 24 in 32, 32; floats for a float stream: the first the
//! endpoint takes), its period the device's own, the render's floats written as those integers — a 16 or 24-bit
//! sample exactly as it was: bit-perfect, Windows' mixer and volume out of the way; where the endpoint takes none of
//! them (or another app holds it), the shared stream.
//!
//! (stage 18: kompoz-media's own engine's; stage 20: this library's, the media engine's sound playing through it.)
//!
//! An FFI module: what WASAPI hands out is raw; each `unsafe` block says why it holds.

#![allow(unsafe_code)]

use super::wasapi_devices::{default_id, endpoint, exclusive_formats, extensible, plays_exclusively};
use super::{OutputConfig, OutputDevice, OutputFormat, Render};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, mpsc};
use windows::Win32::Foundation::{CloseHandle, HANDLE};
use windows::Win32::Media::Audio::{
    AUDCLNT_E_BUFFER_SIZE_NOT_ALIGNED, AUDCLNT_E_DEVICE_INVALIDATED, AUDCLNT_SHAREMODE_EXCLUSIVE,
    AUDCLNT_SHAREMODE_SHARED, AUDCLNT_STREAMFLAGS_AUTOCONVERTPCM, AUDCLNT_STREAMFLAGS_EVENTCALLBACK,
    AUDCLNT_STREAMFLAGS_SRC_DEFAULT_QUALITY, AUDCLNT_STREAMOPTIONS_NONE, AUDIO_STREAM_CATEGORY, AudioClientProperties,
    IAudioClient, IAudioClient2, IAudioRenderClient, IAudioSessionControl, IMMDevice, IMMDeviceEnumerator,
    MMDeviceEnumerator, WAVEFORMATEX, WAVEFORMATEXTENSIBLE, eConsole, eRender,
};
use windows::Win32::System::Com::{
    CLSCTX_ALL, COINIT_MULTITHREADED, CoCreateInstance, CoInitializeEx, CoTaskMemFree, CoUninitialize,
};
use windows::Win32::System::Threading::{CreateEventW, SetEvent, WaitForSingleObject};
use windows::core::{HSTRING, Interface};

/// `WAVE_FORMAT_IEEE_FLOAT`.
const IEEE_FLOAT: u16 = 3;

/// What the output's thread and the output share.
struct Shared {
    running: AtomicBool,
    stop: AtomicBool,
    lost: AtomicBool,
    /// Set to wake the thread (a start, a stop, the end).
    wake: HANDLE,
}

// SAFETY: an event handle, usable from any thread.
unsafe impl Send for Shared {}
// SAFETY: as above; the rest of it is atomics.
unsafe impl Sync for Shared {}

struct WasapiDevice {
    shared: Arc<Shared>,
    format: OutputFormat,
    latency_us: i64,
    thread: Option<std::thread::JoinHandle<()>>,
}

/// The thread's WASAPI objects.
struct Stream {
    client: IAudioClient,
    render: IAudioRenderClient,
    event: HANDLE,
    size: u32,
    latency_hns: i64,
    /// (stage 21) An exclusive stream's: what the render's floats are written as, and the bytes of a sample.
    exclusive: Option<(i32, usize)>,
    /// The endpoint's id, and its mix format's rate (a shared stream's device rate).
    endpoint: Option<String>,
    device_rate: u32,
}

impl Drop for Stream {
    fn drop(&mut self) {
        // SAFETY: the event made by `open_stream`, closed once.
        unsafe {
            let _ = self.client.Stop();
            let _ = CloseHandle(self.event);
        }
    }
}

/// The endpoint's stream for `config` (the thread's COM initialized): the chosen endpoint's, else the default's;
/// exclusive where asked for and taken, else shared.
fn open_stream(config: &OutputConfig, format: OutputFormat) -> windows::core::Result<Stream> {
    // SAFETY: COM calls on objects made here.
    let (enumerator, device) = unsafe {
        let enumerator: IMMDeviceEnumerator = CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)?;
        let chosen = config.device.as_deref().and_then(|id| endpoint(&enumerator, id));
        let device = match chosen {
            Some(d) => d,
            None => enumerator.GetDefaultAudioEndpoint(eRender, eConsole)?,
        };
        (enumerator, device)
    };
    let _ = enumerator;
    if config.exclusive {
        match open_exclusive(config, format.clone(), &device) {
            Ok(Some(stream)) => return Ok(stream),
            Ok(None) => kompoz_platform_sys::system::log(&format!(
                "kompoz: audio: the endpoint takes no exclusive stream of {} Hz × {} channels: shared",
                format.sample_rate, format.channels
            )),
            Err(e) => kompoz_platform_sys::system::log(&format!("kompoz: audio: no exclusive stream ({e}): shared")),
        }
    }
    open_shared(config, format, &device)
}

/// A client of `device`, its category set (before it is initialized; Windows 8 and later).
fn client_of(config: &OutputConfig, device: &IMMDevice) -> windows::core::Result<IAudioClient> {
    // SAFETY: COM calls on objects made here; the properties live through the call that copies them.
    unsafe {
        let client: IAudioClient = device.Activate(CLSCTX_ALL, None)?;
        if let Ok(client2) = client.cast::<IAudioClient2>() {
            let properties = AudioClientProperties {
                cbSize: size_of::<AudioClientProperties>() as u32,
                bIsOffload: false.into(),
                eCategory: AUDIO_STREAM_CATEGORY(config.windows_category()),
                Options: AUDCLNT_STREAMOPTIONS_NONE,
            };
            let _ = client2.SetClientProperties(&properties);
        }
        Ok(client)
    }
}

/// The stream's event, render client and session's name, the client initialized.
fn finish(
    config: &OutputConfig,
    client: IAudioClient,
    exclusive: Option<(i32, usize)>,
    device: &IMMDevice,
    device_rate: u32,
) -> windows::core::Result<Stream> {
    // SAFETY: COM calls on the initialized client; the event closed by the stream's Drop.
    unsafe {
        if let Ok(session) = client.GetService::<IAudioSessionControl>() {
            let _ = session.SetDisplayName(&HSTRING::from(config.stream_name()), std::ptr::null());
        }
        let event = CreateEventW(None, false, false, None)?;
        let stream = Stream {
            render: client.GetService()?,
            size: client.GetBufferSize()?,
            latency_hns: client.GetStreamLatency().unwrap_or(0),
            client,
            event,
            exclusive,
            endpoint: super::wasapi_devices::id_of(device),
            device_rate,
        };
        stream.client.SetEventHandle(stream.event)?;
        Ok(stream)
    }
}

/// A shared stream of floats on `device`, converted to its mix format.
fn open_shared(config: &OutputConfig, format: OutputFormat, device: &IMMDevice) -> windows::core::Result<Stream> {
    let channels = format.channels as u16;
    let wave = WAVEFORMATEX {
        wFormatTag: IEEE_FLOAT,
        nChannels: channels,
        nSamplesPerSec: format.sample_rate,
        nAvgBytesPerSec: format.sample_rate * 4 * u32::from(channels),
        nBlockAlign: 4 * channels,
        wBitsPerSample: 32,
        cbSize: 0,
    };
    let buffer_hns = i64::from(config.device_buffer_ms()) * 2 * 10_000;
    let client = client_of(config, device)?;
    // SAFETY: COM calls on the client; `wave` lives through the call that copies it; the mix format freed once.
    let mix_rate = unsafe {
        client.Initialize(
            AUDCLNT_SHAREMODE_SHARED,
            AUDCLNT_STREAMFLAGS_EVENTCALLBACK
                | AUDCLNT_STREAMFLAGS_AUTOCONVERTPCM
                | AUDCLNT_STREAMFLAGS_SRC_DEFAULT_QUALITY,
            buffer_hns,
            0,
            &wave,
            None,
        )?;
        match client.GetMixFormat() {
            Ok(mix) => {
                let rate = (*mix).nSamplesPerSec;
                CoTaskMemFree(Some(mix as *const _));
                rate
            }
            Err(_) => 0,
        }
    };
    finish(config, client, None, device, mix_rate)
}

/// An exclusive stream on `device` of the stream's rate and the first of its bit depth's containers the endpoint
/// takes; none where it takes none.
fn open_exclusive(
    config: &OutputConfig,
    format: OutputFormat,
    device: &IMMDevice,
) -> windows::core::Result<Option<Stream>> {
    let channels = format.channels as u16;
    let probe = client_of(config, device)?;
    let Some(&(bits, container, float, written)) =
        exclusive_formats(config.encoding).iter().find(|&&(bits, container, float, _)| {
            plays_exclusively(&probe, &extensible(format.sample_rate, channels, bits, container, float))
        })
    else {
        return Ok(None);
    };
    drop(probe);
    let wave = extensible(format.sample_rate, channels, bits, container, float);
    let wave_ptr = (&wave as *const WAVEFORMATEXTENSIBLE).cast::<WAVEFORMATEX>();
    // SAFETY: COM calls on clients made here; `wave` lives through the calls that copy it.
    unsafe {
        let mut client = client_of(config, device)?;
        let (mut period, mut least) = (0i64, 0i64);
        client.GetDevicePeriod(Some(&mut period), Some(&mut least))?;
        let mut result = client.Initialize(
            AUDCLNT_SHAREMODE_EXCLUSIVE,
            AUDCLNT_STREAMFLAGS_EVENTCALLBACK,
            period,
            period,
            wave_ptr,
            None,
        );
        // (a period the endpoint's buffer doesn't align to: the aligned one, on a new client)
        if let Err(e) = &result
            && e.code() == AUDCLNT_E_BUFFER_SIZE_NOT_ALIGNED
        {
            let frames = client.GetBufferSize()?;
            period = (10_000_000.0 * f64::from(frames) / f64::from(format.sample_rate) + 0.5) as i64;
            client = client_of(config, device)?;
            result = client.Initialize(
                AUDCLNT_SHAREMODE_EXCLUSIVE,
                AUDCLNT_STREAMFLAGS_EVENTCALLBACK,
                period,
                period,
                wave_ptr,
                None,
            );
        }
        result?;
        let bytes = usize::from(container / 8);
        finish(config, client, Some((written, bytes)), device, format.sample_rate).map(Some)
    }
}

/// The output's thread: the endpoint's buffer kept full from the render while running.
fn run(
    config: OutputConfig,
    format: OutputFormat,
    mut render: Render,
    shared: Arc<Shared>,
    opened: mpsc::Sender<Result<(i64, OutputFormat), String>>,
) {
    // SAFETY: COM for this thread, balanced below.
    let com = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
    let stream = match open_stream(&config, format.clone()) {
        Ok(s) => s,
        Err(e) => {
            let _ = opened.send(Err(format!("WASAPI: {e}")));
            if com.is_ok() {
                // SAFETY: balances the CoInitializeEx above.
                unsafe { CoUninitialize() };
            }
            return;
        }
    };
    let rate = f64::from(format.sample_rate.max(1));
    let latency_us = stream.latency_hns / 10;
    let mut opened_format = format.clone();
    opened_format.device = config.device.as_ref().and(stream.endpoint.clone());
    opened_format.device_rate = stream.device_rate;
    if let Some((written, _)) = stream.exclusive {
        opened_format.encoding = written;
        opened_format.exclusive = true;
        // (the stream's own rate and bit depth, written as they are, Windows' mixer and volume out of the way)
        opened_format.bit_perfect = config.bit_perfect;
    }
    let _ = opened.send(Ok((latency_us + (f64::from(stream.size) * 1_000_000.0 / rate) as i64, opened_format)));
    let c = format.channels;
    let mut started = false;
    let mut scratch: Vec<f32> = Vec::new();
    // (stage 21) the default endpoint, looked at now and then while the output plays to it: another one made the
    // default loses it
    // SAFETY: a COM object of this thread's.
    let enumerator: Option<IMMDeviceEnumerator> =
        unsafe { CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL) }.ok();
    let follows_default = config.device.is_none();
    let mut turns = 0u32;
    while !shared.stop.load(Ordering::Relaxed) {
        turns = turns.wrapping_add(1);
        if follows_default
            && turns.is_multiple_of(50)
            && let Some(e) = enumerator.as_ref()
            && default_id(e).is_some_and(|id| Some(id) != stream.endpoint)
        {
            shared.lost.store(true, Ordering::Relaxed);
            break;
        }
        let running = shared.running.load(Ordering::Relaxed);
        if running != started {
            started = running;
            // SAFETY: the stream's client, alive.
            let _ = unsafe { if running { stream.client.Start() } else { stream.client.Stop() } };
        }
        if running && let Some((written, bytes)) = stream.exclusive {
            // (an exclusive stream: the whole buffer each period, the render's floats written as the stream's samples)
            let frames = stream.size;
            scratch.resize(frames as usize * c, 0.0);
            let _ = render(&mut scratch, latency_us);
            // SAFETY: the buffer WASAPI hands out holds `frames` frames of `c` samples of `bytes` until released.
            let result = unsafe {
                stream.render.GetBuffer(frames).and_then(|data| {
                    let out = std::slice::from_raw_parts_mut(data, frames as usize * c * bytes);
                    crate::format::encode_samples(&scratch, written, out);
                    stream.render.ReleaseBuffer(frames, 0)
                })
            };
            if let Err(e) = result {
                if e.code() != AUDCLNT_E_DEVICE_INVALIDATED {
                    kompoz_platform_sys::system::log(&format!("kompoz: audio: WASAPI: {e}"));
                }
                shared.lost.store(true, Ordering::Relaxed);
                break;
            }
        } else if running {
            // SAFETY: the buffer WASAPI hands out holds `free` frames of `c` floats until released.
            let result = unsafe {
                stream.client.GetCurrentPadding().and_then(|padding| {
                    let free = stream.size.saturating_sub(padding);
                    if free > 0 {
                        let data = stream.render.GetBuffer(free)?;
                        let out = std::slice::from_raw_parts_mut(data.cast::<f32>(), free as usize * c);
                        // (the first frame heard after the stream's latency and what its buffer holds before it)
                        let _ = render(out, latency_us + (f64::from(padding) * 1_000_000.0 / rate) as i64);
                        stream.render.ReleaseBuffer(free, 0)?;
                    }
                    Ok(())
                })
            };
            if let Err(e) = result {
                // (the endpoint gone (AUDCLNT_E_DEVICE_INVALIDATED) or failing: the user opens the default again)
                if e.code() != AUDCLNT_E_DEVICE_INVALIDATED {
                    kompoz_platform_sys::system::log(&format!("kompoz: audio: WASAPI: {e}"));
                }
                shared.lost.store(true, Ordering::Relaxed);
                break;
            }
        }
        // (running: until the endpoint wants more (every few ms); paused: until started or ended)
        // SAFETY: live event handles.
        let _ = unsafe { WaitForSingleObject(if running { stream.event } else { shared.wake }, 200) };
    }
    drop(stream);
    if com.is_ok() {
        // SAFETY: balances the CoInitializeEx above, the stream's objects released.
        unsafe { CoUninitialize() };
    }
}

pub(super) fn open(config: &OutputConfig, render: Render) -> Result<Box<dyn OutputDevice>, String> {
    let format = OutputFormat::new(config.sample_rate, config.channels.clamp(1, 2));
    // SAFETY: an auto-reset event, closed in `Drop`.
    let wake = unsafe { CreateEventW(None, false, false, None) }.map_err(|e| e.to_string())?;
    let shared = Arc::new(Shared {
        running: AtomicBool::new(false),
        stop: AtomicBool::new(false),
        lost: AtomicBool::new(false),
        wake,
    });
    let (tx, rx) = mpsc::channel();
    let (s, c, f) = (Arc::clone(&shared), config.clone(), format.clone());
    let thread = std::thread::Builder::new()
        .name("kompoz-audio".into())
        .spawn(move || run(c, f, render, s, tx))
        .map_err(|e| e.to_string())?;
    let mut device = WasapiDevice { shared, format, latency_us: 0, thread: Some(thread) };
    (device.latency_us, device.format) = rx.recv().map_err(|e| e.to_string())??;
    Ok(Box::new(device))
}

impl OutputDevice for WasapiDevice {
    fn set_running(&mut self, running: bool) {
        self.shared.running.store(running, Ordering::Relaxed);
        // SAFETY: the shared event, alive until `Drop`.
        let _ = unsafe { SetEvent(self.shared.wake) };
    }

    fn latency_us(&self) -> i64 {
        self.latency_us
    }

    fn format(&self) -> OutputFormat {
        self.format.clone()
    }

    fn lost(&self) -> bool {
        self.shared.lost.load(Ordering::Relaxed)
    }
}

impl Drop for WasapiDevice {
    fn drop(&mut self) {
        self.shared.stop.store(true, Ordering::Relaxed);
        // SAFETY: the shared event, alive until closed below, after the thread has ended.
        unsafe {
            let _ = SetEvent(self.shared.wake);
        }
        if let Some(t) = self.thread.take() {
            let _ = t.join();
        }
        // SAFETY: as above; the thread no longer waits on it.
        unsafe {
            let _ = CloseHandle(self.shared.wake);
        }
    }
}
