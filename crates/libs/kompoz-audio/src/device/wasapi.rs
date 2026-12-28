//! Windows' output: WASAPI's shared-mode stream on the default render endpoint, event-driven, on a thread of its own
//! filling the endpoint's buffer from the render (which never waits: it gives silence when it has nothing). WASAPI
//! converts the stream's rate and float samples to the endpoint's mix format (`AUTOCONVERTPCM`); one or two
//! channels. The buffer asked for is twice the performance mode's device buffer
//! ([`OutputConfig::device_buffer_ms`]). The stream's category follows its usage and content type
//! ([`OutputConfig::windows_category`]: `IAudioClient2::SetClientProperties`); its session's display name (the
//! volume mixer's) is the output's name. The endpoint going (unplugged, the default changed) is told as the output
//! lost: its user opens the new default.
//!
//! (stage 18: kompoz-media's own engine's; stage 20: this library's, the media engine's sound playing through it.)
//!
//! An FFI module: what WASAPI hands out is raw; each `unsafe` block says why it holds.

#![allow(unsafe_code)]

use super::{OutputConfig, OutputDevice, OutputFormat, Render};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, mpsc};
use windows::Win32::Foundation::{CloseHandle, HANDLE};
use windows::Win32::Media::Audio::{
    AUDCLNT_E_DEVICE_INVALIDATED, AUDCLNT_SHAREMODE_SHARED, AUDCLNT_STREAMFLAGS_AUTOCONVERTPCM,
    AUDCLNT_STREAMFLAGS_EVENTCALLBACK, AUDCLNT_STREAMFLAGS_SRC_DEFAULT_QUALITY, AUDCLNT_STREAMOPTIONS_NONE,
    AUDIO_STREAM_CATEGORY, AudioClientProperties, IAudioClient, IAudioClient2, IAudioRenderClient,
    IAudioSessionControl, IMMDeviceEnumerator, MMDeviceEnumerator, WAVEFORMATEX, eConsole, eRender,
};
use windows::Win32::System::Com::{CLSCTX_ALL, COINIT_MULTITHREADED, CoCreateInstance, CoInitializeEx, CoUninitialize};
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

/// The default endpoint's shared stream for `config` (the thread's COM initialized).
fn open_stream(config: &OutputConfig, format: OutputFormat) -> windows::core::Result<Stream> {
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
    // SAFETY: COM calls on objects made here; `wave` and the properties live through the calls that copy them.
    unsafe {
        let enumerator: IMMDeviceEnumerator = CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)?;
        let endpoint = enumerator.GetDefaultAudioEndpoint(eRender, eConsole)?;
        let client: IAudioClient = endpoint.Activate(CLSCTX_ALL, None)?;
        // (the stream's category, before it is initialized; Windows 8 and later)
        if let Ok(client2) = client.cast::<IAudioClient2>() {
            let properties = AudioClientProperties {
                cbSize: size_of::<AudioClientProperties>() as u32,
                bIsOffload: false.into(),
                eCategory: AUDIO_STREAM_CATEGORY(config.windows_category()),
                Options: AUDCLNT_STREAMOPTIONS_NONE,
            };
            let _ = client2.SetClientProperties(&properties);
        }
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
        // (the session's name in the volume mixer)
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
        };
        stream.client.SetEventHandle(stream.event)?;
        Ok(stream)
    }
}

/// The output's thread: the endpoint's buffer kept full from the render while running.
fn run(
    config: OutputConfig,
    format: OutputFormat,
    mut render: Render,
    shared: Arc<Shared>,
    opened: mpsc::Sender<Result<i64, String>>,
) {
    // SAFETY: COM for this thread, balanced below.
    let com = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
    let stream = match open_stream(&config, format) {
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
    let _ = opened.send(Ok(latency_us + (f64::from(stream.size) * 1_000_000.0 / rate) as i64));
    let c = format.channels;
    let mut started = false;
    while !shared.stop.load(Ordering::Relaxed) {
        let running = shared.running.load(Ordering::Relaxed);
        if running != started {
            started = running;
            // SAFETY: the stream's client, alive.
            let _ = unsafe { if running { stream.client.Start() } else { stream.client.Stop() } };
        }
        if running {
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
    let format = OutputFormat { sample_rate: config.sample_rate, channels: config.channels.clamp(1, 2) };
    // SAFETY: an auto-reset event, closed in `Drop`.
    let wake = unsafe { CreateEventW(None, false, false, None) }.map_err(|e| e.to_string())?;
    let shared = Arc::new(Shared {
        running: AtomicBool::new(false),
        stop: AtomicBool::new(false),
        lost: AtomicBool::new(false),
        wake,
    });
    let (tx, rx) = mpsc::channel();
    let (s, c) = (Arc::clone(&shared), config.clone());
    let thread = std::thread::Builder::new()
        .name("kompoz-audio".into())
        .spawn(move || run(c, format, render, s, tx))
        .map_err(|e| e.to_string())?;
    let mut device = WasapiDevice { shared, format, latency_us: 0, thread: Some(thread) };
    device.latency_us = rx.recv().map_err(|e| e.to_string())??;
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
        self.format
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
