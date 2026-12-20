//! (stage 18) Where KompozR's own engine plays its sound on Windows: WASAPI's shared-mode stream on the default
//! render endpoint, event-driven, on a thread of its own filling the endpoint's buffer from the engine's
//! [`SoundFeed`] (which never waits: it hands out silence when it can't). WASAPI converts the stream's rate and
//! float samples to the endpoint's mix format (`AUTOCONVERTPCM`); streams of more than two channels are mixed into
//! two by the engine. The latency told to the feed is what the endpoint's buffer holds and the stream's own: the
//! frame being heard. The endpoint going (unplugged, the default changed) is told as the device lost: the engine
//! opens the new default.
//!
//! An FFI module: what WASAPI hands out is raw; each `unsafe` block says why it holds.

#![allow(unsafe_code)]

use kompoz_media_engine::software_video::sound::{SoundDevice, SoundDeviceOpener, SoundFeed, SoundFormat};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, mpsc};
use windows::Win32::Foundation::{CloseHandle, HANDLE};
use windows::Win32::Media::Audio::{
    AUDCLNT_E_DEVICE_INVALIDATED, AUDCLNT_SHAREMODE_SHARED, AUDCLNT_STREAMFLAGS_AUTOCONVERTPCM,
    AUDCLNT_STREAMFLAGS_EVENTCALLBACK, AUDCLNT_STREAMFLAGS_SRC_DEFAULT_QUALITY, IAudioClient, IAudioRenderClient,
    IMMDeviceEnumerator, MMDeviceEnumerator, WAVEFORMATEX, eConsole, eRender,
};
use windows::Win32::System::Com::{CLSCTX_ALL, COINIT_MULTITHREADED, CoCreateInstance, CoInitializeEx, CoUninitialize};
use windows::Win32::System::Threading::{CreateEventW, SetEvent, WaitForSingleObject};

/// `WAVE_FORMAT_IEEE_FLOAT`.
const IEEE_FLOAT: u16 = 3;
/// The endpoint buffer asked for: 100 ms (in 100 ns).
const BUFFER_HNS: i64 = 1_000_000;

/// What the device's thread and the device share.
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
    format: SoundFormat,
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

/// The default endpoint's shared stream for `format` (the thread's COM initialized).
fn open_stream(format: SoundFormat) -> windows::core::Result<Stream> {
    let channels = format.channels as u16;
    let wave = WAVEFORMATEX {
        wFormatTag: IEEE_FLOAT,
        nChannels: channels,
        nSamplesPerSec: format.rate,
        nAvgBytesPerSec: format.rate * 4 * u32::from(channels),
        nBlockAlign: 4 * channels,
        wBitsPerSample: 32,
        cbSize: 0,
    };
    // SAFETY: COM calls on objects made here; `wave` lives through `Initialize`, which copies it.
    unsafe {
        let enumerator: IMMDeviceEnumerator = CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)?;
        let endpoint = enumerator.GetDefaultAudioEndpoint(eRender, eConsole)?;
        let client: IAudioClient = endpoint.Activate(CLSCTX_ALL, None)?;
        client.Initialize(
            AUDCLNT_SHAREMODE_SHARED,
            AUDCLNT_STREAMFLAGS_EVENTCALLBACK
                | AUDCLNT_STREAMFLAGS_AUTOCONVERTPCM
                | AUDCLNT_STREAMFLAGS_SRC_DEFAULT_QUALITY,
            BUFFER_HNS,
            0,
            &wave,
            None,
        )?;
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

/// The device's thread: the endpoint's buffer kept full from the feed while running.
fn run(format: SoundFormat, feed: Arc<SoundFeed>, shared: Arc<Shared>, opened: mpsc::Sender<Result<i64, String>>) {
    // SAFETY: COM for this thread, balanced below.
    let com = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
    let stream = match open_stream(format) {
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
    let rate = f64::from(format.rate.max(1));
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
            feed.set_running(running);
        }
        if running {
            // SAFETY: the buffer WASAPI hands out holds `free` frames of `c` floats until released.
            let result = unsafe {
                stream.client.GetCurrentPadding().and_then(|padding| {
                    let free = stream.size.saturating_sub(padding);
                    if free > 0 {
                        let data = stream.render.GetBuffer(free)?;
                        let out = std::slice::from_raw_parts_mut(data.cast::<f32>(), free as usize * c);
                        feed.pull(out);
                        stream.render.ReleaseBuffer(free, 0)?;
                    }
                    // (the frame heard: the stream's latency and what its buffer holds before it)
                    feed.set_latency_us(latency_us + (f64::from(padding + free) * 1_000_000.0 / rate) as i64);
                    Ok(())
                })
            };
            if let Err(e) = result {
                // (the endpoint gone (AUDCLNT_E_DEVICE_INVALIDATED) or failing: the engine opens the default again)
                if e.code() != AUDCLNT_E_DEVICE_INVALIDATED {
                    kompoz_media_engine::TaggedLogger::new("SoftwareSound").w(|| format!("WASAPI: {e}"));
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

impl WasapiDevice {
    fn open(format: SoundFormat, feed: Arc<SoundFeed>) -> Result<WasapiDevice, String> {
        let format = SoundFormat { rate: format.rate, channels: format.channels.clamp(1, 2) };
        // SAFETY: an auto-reset event, closed in `Drop`.
        let wake = unsafe { CreateEventW(None, false, false, None) }.map_err(|e| e.to_string())?;
        let shared = Arc::new(Shared {
            running: AtomicBool::new(false),
            stop: AtomicBool::new(false),
            lost: AtomicBool::new(false),
            wake,
        });
        let (tx, rx) = mpsc::channel();
        let s = Arc::clone(&shared);
        let thread = std::thread::Builder::new()
            .name("kompoz-sound".into())
            .spawn(move || run(format, feed, s, tx))
            .map_err(|e| e.to_string())?;
        let mut device = WasapiDevice { shared, format, latency_us: 0, thread: Some(thread) };
        device.latency_us = rx.recv().map_err(|e| e.to_string())??;
        Ok(device)
    }
}

impl SoundDevice for WasapiDevice {
    fn set_running(&mut self, running: bool) {
        self.shared.running.store(running, Ordering::Relaxed);
        // SAFETY: the shared event, alive until `Drop`.
        let _ = unsafe { SetEvent(self.shared.wake) };
    }

    fn latency_us(&self) -> i64 {
        self.latency_us
    }

    fn format(&self) -> SoundFormat {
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

/// The sound output of KompozR's own engine on Windows.
pub(super) fn opener() -> SoundDeviceOpener {
    Arc::new(|format, feed| WasapiDevice::open(format, feed).map(|d| Box::new(d) as Box<dyn SoundDevice>))
}
