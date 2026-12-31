//! Linux's output: a PulseAudio stream (PipeWire's pulse server too, `pipewire-pulse`), through libpulse loaded at
//! run time (no build-time dependency). A threaded main loop of its own per output; the stream's write callback (on
//! that loop's thread) pulls from the render as the server asks for bytes, so an underrun of the render's is silence
//! the server plays and the stream never runs dry. The stream carries the output's name (`media.name`), its role
//! (`media.role`, from the usage and content type) and the app's name and id; `KOMPOZ_AUDIO_SINK` names the sink it
//! plays to (a test's null sink), else the server's default (followed as it changes). Floats, the output's rate and
//! channels (one or two); the server converts. The buffer asked for is twice the performance mode's device buffer
//! ([`OutputConfig::device_buffer_ms`]), the server adjusting its latency to it.
//!
//! An FFI module: what libpulse hands out is raw; each `unsafe` block says why it holds.

#![allow(unsafe_code)]

use super::{OutputConfig, OutputDevice, OutputFormat, Render};
use kompoz_platform_sys::dl::Library;
use std::ffi::{CStr, CString, c_char, c_int, c_void};
use std::sync::atomic::{AtomicBool, AtomicI64, Ordering};
use std::sync::{Arc, OnceLock};

type Cb = Option<unsafe extern "C" fn(*mut c_void, *mut c_void)>;
type WriteCb = Option<unsafe extern "C" fn(*mut c_void, usize, *mut c_void)>;
type SuccessCb = Option<unsafe extern "C" fn(*mut c_void, c_int, *mut c_void)>;

/// libpulse's functions this module calls (looked up by name; what each is, its declaration here says).
macro_rules! functions {
    ($($name:ident: fn($($arg:ty),*) $(-> $ret:ty)?;)*) => {
        #[allow(non_snake_case)]
        struct Fns { $($name: unsafe extern "C" fn($($arg),*) $(-> $ret)?,)* }

        impl Fns {
            fn load(lib: &Library) -> Result<Fns, String> {
                Ok(Fns { $($name: {
                    let name = concat!(stringify!($name), "\0");
                    let p = lib
                        .symbol(CStr::from_bytes_with_nul(name.as_bytes()).expect("a C string"))
                        .ok_or_else(|| format!("libpulse has no {}", stringify!($name)))?;
                    // SAFETY: the symbol is libpulse's function of that name, declared here as its header does.
                    unsafe { std::mem::transmute::<*mut c_void, unsafe extern "C" fn($($arg),*) $(-> $ret)?>(p) }
                },)* })
            }
        }
    };
}

functions! {
    pa_threaded_mainloop_new: fn() -> *mut c_void;
    pa_threaded_mainloop_free: fn(*mut c_void);
    pa_threaded_mainloop_start: fn(*mut c_void) -> c_int;
    pa_threaded_mainloop_stop: fn(*mut c_void);
    pa_threaded_mainloop_lock: fn(*mut c_void);
    pa_threaded_mainloop_unlock: fn(*mut c_void);
    pa_threaded_mainloop_wait: fn(*mut c_void);
    pa_threaded_mainloop_signal: fn(*mut c_void, c_int);
    pa_threaded_mainloop_get_api: fn(*mut c_void) -> *mut c_void;
    pa_proplist_new: fn() -> *mut c_void;
    pa_proplist_sets: fn(*mut c_void, *const c_char, *const c_char) -> c_int;
    pa_proplist_free: fn(*mut c_void);
    pa_context_new_with_proplist: fn(*mut c_void, *const c_char, *mut c_void) -> *mut c_void;
    pa_context_set_state_callback: fn(*mut c_void, Cb, *mut c_void);
    pa_context_connect: fn(*mut c_void, *const c_char, c_int, *const c_void) -> c_int;
    pa_context_get_state: fn(*mut c_void) -> c_int;
    pa_context_errno: fn(*mut c_void) -> c_int;
    pa_context_disconnect: fn(*mut c_void);
    pa_context_unref: fn(*mut c_void);
    pa_strerror: fn(c_int) -> *const c_char;
    pa_stream_new_with_proplist: fn(*mut c_void, *const c_char, *const SampleSpec, *const c_void, *mut c_void) -> *mut c_void;
    pa_stream_set_state_callback: fn(*mut c_void, Cb, *mut c_void);
    pa_stream_set_write_callback: fn(*mut c_void, WriteCb, *mut c_void);
    pa_stream_connect_playback: fn(*mut c_void, *const c_char, *const BufferAttr, c_int, *const c_void, *mut c_void) -> c_int;
    pa_stream_get_state: fn(*mut c_void) -> c_int;
    pa_stream_write: fn(*mut c_void, *const c_void, usize, Option<unsafe extern "C" fn(*mut c_void)>, i64, c_int) -> c_int;
    pa_stream_writable_size: fn(*mut c_void) -> usize;
    pa_stream_cork: fn(*mut c_void, c_int, SuccessCb, *mut c_void) -> *mut c_void;
    pa_stream_flush: fn(*mut c_void, SuccessCb, *mut c_void) -> *mut c_void;
    pa_operation_unref: fn(*mut c_void);
    pa_stream_get_latency: fn(*mut c_void, *mut u64, *mut c_int) -> c_int;
    pa_stream_disconnect: fn(*mut c_void) -> c_int;
    pa_stream_unref: fn(*mut c_void);
    pa_stream_get_device_name: fn(*mut c_void) -> *const c_char;
    pa_stream_set_moved_callback: fn(*mut c_void, Cb, *mut c_void);
    pa_proplist_gets: fn(*mut c_void, *const c_char) -> *const c_char;
    pa_operation_get_state: fn(*mut c_void) -> c_int;
    pa_context_get_server_info: fn(*mut c_void, ServerInfoCb, *mut c_void) -> *mut c_void;
    pa_context_get_sink_info_list: fn(*mut c_void, SinkInfoCb, *mut c_void) -> *mut c_void;
    pa_context_get_sink_info_by_name: fn(*mut c_void, *const c_char, SinkInfoCb, *mut c_void) -> *mut c_void;
    pa_context_set_subscribe_callback: fn(*mut c_void, SubscribeCb, *mut c_void);
    pa_context_subscribe: fn(*mut c_void, c_int, SuccessCb, *mut c_void) -> *mut c_void;
}

type ServerInfoCb = Option<unsafe extern "C" fn(*mut c_void, *const ServerInfo, *mut c_void)>;
type SinkInfoCb = Option<unsafe extern "C" fn(*mut c_void, *const SinkInfo, c_int, *mut c_void)>;
type SubscribeCb = Option<unsafe extern "C" fn(*mut c_void, c_int, u32, *mut c_void)>;

/// `pa_channel_map` (`PA_CHANNELS_MAX` positions).
#[repr(C)]
struct ChannelMap {
    channels: u8,
    map: [c_int; 32],
}

/// `pa_cvolume`.
#[repr(C)]
struct CVolume {
    channels: u8,
    values: [u32; 32],
}

/// `pa_server_info`.
#[repr(C)]
struct ServerInfo {
    user_name: *const c_char,
    host_name: *const c_char,
    server_version: *const c_char,
    server_name: *const c_char,
    sample_spec: SampleSpec,
    default_sink_name: *const c_char,
    default_source_name: *const c_char,
    cookie: u32,
    channel_map: ChannelMap,
}

/// `pa_sink_port_info`'s first fields (what is read of the active port: its name).
#[repr(C)]
struct PortInfo {
    name: *const c_char,
    description: *const c_char,
}

/// `pa_sink_info` (libpulse 1.0's and later: the fields read are where every version has them).
#[repr(C)]
struct SinkInfo {
    name: *const c_char,
    index: u32,
    description: *const c_char,
    sample_spec: SampleSpec,
    channel_map: ChannelMap,
    owner_module: u32,
    volume: CVolume,
    mute: c_int,
    monitor_source: u32,
    monitor_source_name: *const c_char,
    latency: u64,
    driver: *const c_char,
    flags: c_int,
    proplist: *mut c_void,
    configured_latency: u64,
    base_volume: u32,
    state: c_int,
    n_volume_steps: u32,
    card: u32,
    n_ports: u32,
    ports: *mut *mut PortInfo,
    active_port: *mut PortInfo,
    n_formats: u8,
    formats: *mut *mut c_void,
}

/// `pa_sample_spec`.
#[repr(C)]
struct SampleSpec {
    format: c_int,
    rate: u32,
    channels: u8,
}

/// `pa_buffer_attr` (`u32::MAX`: the server's choice).
#[repr(C)]
struct BufferAttr {
    maxlength: u32,
    tlength: u32,
    prebuf: u32,
    minreq: u32,
    fragsize: u32,
}

const SAMPLE_FLOAT32LE: c_int = 5;
const CONTEXT_NOAUTOSPAWN: c_int = 1;
const CONTEXT_READY: c_int = 4;
const CONTEXT_FAILED: c_int = 5;
const CONTEXT_TERMINATED: c_int = 6;
const STREAM_READY: c_int = 2;
const STREAM_FAILED: c_int = 3;
const STREAM_TERMINATED: c_int = 4;
const STREAM_START_CORKED: c_int = 0x1;
const STREAM_INTERPOLATE_TIMING: c_int = 0x2;
const STREAM_AUTO_TIMING_UPDATE: c_int = 0x8;
const STREAM_ADJUST_LATENCY: c_int = 0x2000;
const SEEK_RELATIVE: c_int = 0;
const OPERATION_RUNNING: c_int = 0;
const SUBSCRIPTION_MASK_SINK: c_int = 0x0001;
const SUBSCRIPTION_MASK_SERVER: c_int = 0x0080;
const SUBSCRIPTION_MASK_CARD: c_int = 0x0200;

pub(super) struct Pulse {
    _lib: Library,
    f: Fns,
}

/// libpulse, loaded once (kept for the process: its functions are held by the outputs).
pub(super) fn pulse() -> Result<&'static Pulse, String> {
    static PULSE: OnceLock<Result<Pulse, String>> = OnceLock::new();
    PULSE
        .get_or_init(|| {
            let lib = Library::open_kept(&["libpulse.so.0", "libpulse.so"])?;
            let f = Fns::load(&lib)?;
            Ok(Pulse { _lib: lib, f })
        })
        .as_ref()
        .map_err(Clone::clone)
}

/// What the output and its loop's callbacks share.
#[derive(Default)]
struct State {
    running: AtomicBool,
    lost: AtomicBool,
    latency_us: AtomicI64,
    /// (stage 21) The sink the stream plays to now (the server moves it as its sink goes, or the user moves it).
    sink: std::sync::Mutex<Option<String>>,
}

/// What the loop's callbacks are given: the render (reached only under the loop's lock) and the shared state.
struct User {
    f: &'static Fns,
    mainloop: *mut c_void,
    render: Render,
    samples: Vec<f32>,
    channels: usize,
    state: Arc<State>,
}

unsafe extern "C" fn context_state(_context: *mut c_void, user: *mut c_void) {
    // SAFETY: `user` is the output's `User`, alive while its context has this callback; the loop's lock is held.
    let u = unsafe { &*(user as *const User) };
    // SAFETY: the loop's own call, with its lock held.
    unsafe { (u.f.pa_threaded_mainloop_signal)(u.mainloop, 0) };
}

unsafe extern "C" fn stream_state(stream: *mut c_void, user: *mut c_void) {
    // SAFETY: as `context_state`'s.
    let u = unsafe { &*(user as *const User) };
    // SAFETY: the stream calling back, alive; the loop's lock held.
    let state = unsafe { (u.f.pa_stream_get_state)(stream) };
    if matches!(state, STREAM_FAILED | STREAM_TERMINATED) {
        u.state.lost.store(true, Ordering::Relaxed);
    }
    // SAFETY: as `context_state`'s.
    unsafe { (u.f.pa_threaded_mainloop_signal)(u.mainloop, 0) };
}

unsafe extern "C" fn stream_moved(stream: *mut c_void, user: *mut c_void) {
    // SAFETY: as `context_state`'s.
    let u = unsafe { &*(user as *const User) };
    // SAFETY: the stream calling back, alive; the name is the stream's (copied at once).
    let name = unsafe { c_text((u.f.pa_stream_get_device_name)(stream)) };
    *u.state.sink.lock().unwrap_or_else(|e| e.into_inner()) = name;
}

/// A C string's text (none for null).
///
/// # Safety
/// `p` null or a valid C string.
unsafe fn c_text(p: *const c_char) -> Option<String> {
    // SAFETY: as the caller says.
    (!p.is_null()).then(|| unsafe { CStr::from_ptr(p) }.to_string_lossy().into_owned())
}

unsafe extern "C" fn stream_write(stream: *mut c_void, bytes: usize, user: *mut c_void) {
    // SAFETY: `user` is the output's `User`; the loop's thread is the only one touching its render and samples (the
    // output's own calls take the loop's lock, which the loop holds while calling back).
    let u = unsafe { &mut *(user as *mut User) };
    // SAFETY: as above.
    unsafe { fill(u, stream, bytes) };
}

/// `bytes` of the render's samples (whole frames) written to the stream; nothing while the output doesn't run (the
/// server's ask is answered as it runs again: [`PulseDevice::set_running`]).
///
/// # Safety
/// The loop's lock held (its thread, or the output's under the lock); `stream` the output's.
unsafe fn fill(u: &mut User, stream: *mut c_void, bytes: usize) {
    if !u.state.running.load(Ordering::Relaxed) {
        return;
    }
    let frames = bytes / (4 * u.channels);
    if frames == 0 {
        return;
    }
    let (mut usec, mut negative) = (0u64, 0 as c_int);
    // SAFETY: a live stream, two out-pointers to locals.
    if unsafe { (u.f.pa_stream_get_latency)(stream, &mut usec, &mut negative) } == 0 {
        let latency = if negative != 0 { 0 } else { usec as i64 };
        u.state.latency_us.store(latency, Ordering::Relaxed);
    }
    u.samples.resize(frames * u.channels, 0.0);
    let _ = (u.render)(&mut u.samples, u.state.latency_us.load(Ordering::Relaxed));
    // SAFETY: the samples' bytes, copied by libpulse before it returns (no free callback).
    unsafe {
        (u.f.pa_stream_write)(stream, u.samples.as_ptr().cast(), frames * u.channels * 4, None, 0, SEEK_RELATIVE);
    }
}

struct PulseDevice {
    f: &'static Fns,
    mainloop: *mut c_void,
    context: *mut c_void,
    stream: *mut c_void,
    user: *mut User,
    state: Arc<State>,
    format: OutputFormat,
}

// SAFETY: the loop's objects are used under the loop's lock (libpulse's threaded loop is made for that) from any
// thread; `user` is reached by the loop's callbacks and, under the lock, by the output.
unsafe impl Send for PulseDevice {}

impl PulseDevice {
    /// The context's error, as libpulse says it.
    fn error(&self) -> String {
        // SAFETY: a live context; pa_strerror returns a static string.
        unsafe {
            let e = (self.f.pa_strerror)((self.f.pa_context_errno)(self.context));
            if e.is_null() { "unknown error".into() } else { CStr::from_ptr(e).to_string_lossy().into_owned() }
        }
    }

    /// A call under the loop's lock.
    fn locked<R>(&self, f: impl FnOnce() -> R) -> R {
        // SAFETY: the live loop, its lock taken and given back around `f`.
        unsafe { (self.f.pa_threaded_mainloop_lock)(self.mainloop) };
        let r = f();
        // SAFETY: as above.
        unsafe { (self.f.pa_threaded_mainloop_unlock)(self.mainloop) };
        r
    }
}

/// A property list of `pairs` (none of whose values is empty).
///
/// # Safety
/// The list returned is the caller's to free.
unsafe fn proplist(f: &Fns, pairs: &[(&CStr, &str)]) -> *mut c_void {
    // SAFETY: a new list, set with valid C strings.
    unsafe {
        let list = (f.pa_proplist_new)();
        for (key, value) in pairs {
            if value.is_empty() {
                continue;
            }
            if let Ok(v) = CString::new(*value) {
                (f.pa_proplist_sets)(list, key.as_ptr(), v.as_ptr());
            }
        }
        list
    }
}

pub(super) fn open(config: &OutputConfig, render: Render) -> Result<Box<dyn OutputDevice>, String> {
    let p = pulse()?;
    let f = &p.f;
    let channels = config.channels.clamp(1, 2);
    let name = config.stream_name();
    let app = kompoz_platform_sys::system::app_name();
    let app = if app.is_empty() { name.clone() } else { app };
    let c_app = CString::new(app.as_str()).unwrap_or_default();
    let c_name = CString::new(name.as_str()).unwrap_or_default();
    // (stage 21) the sink chosen, else the test's (`KOMPOZ_AUDIO_SINK`), else the server's default
    let sink = config
        .device
        .clone()
        .or_else(|| std::env::var("KOMPOZ_AUDIO_SINK").ok())
        .filter(|s| !s.is_empty())
        .and_then(|s| CString::new(s).ok());
    // SAFETY: a new threaded loop, checked.
    let mainloop = unsafe { (f.pa_threaded_mainloop_new)() };
    if mainloop.is_null() {
        return Err("libpulse: no main loop".into());
    }
    let state = Arc::new(State::default());
    let user =
        Box::into_raw(Box::new(User { f, mainloop, render, samples: Vec::new(), channels, state: Arc::clone(&state) }));
    let mut format = OutputFormat::new(config.sample_rate, channels);
    format.device = config.device.clone();
    let mut device =
        PulseDevice { f, mainloop, context: std::ptr::null_mut(), stream: std::ptr::null_mut(), user, state, format };
    // SAFETY: libpulse's calls in the order its threaded loop wants them: the context made and connected, the loop
    // started, then everything under its lock; each pointer passed lives through its call (the property lists are
    // copied); `user` outlives the callbacks (Drop clears them before freeing it).
    unsafe {
        let api = (f.pa_threaded_mainloop_get_api)(mainloop);
        let id = kompoz_platform_sys::system::app_id();
        let props = proplist(f, &[(c"application.name", &app), (c"application.id", &id)]);
        device.context = (f.pa_context_new_with_proplist)(api, c_app.as_ptr(), props);
        (f.pa_proplist_free)(props);
        if device.context.is_null() {
            return Err("libpulse: no context".into());
        }
        (f.pa_context_set_state_callback)(device.context, Some(context_state), user.cast());
        if (f.pa_context_connect)(device.context, std::ptr::null(), CONTEXT_NOAUTOSPAWN, std::ptr::null()) < 0 {
            return Err(format!("PulseAudio: {}", device.error()));
        }
        if (f.pa_threaded_mainloop_start)(mainloop) < 0 {
            return Err("libpulse: the main loop didn't start".into());
        }
        (f.pa_threaded_mainloop_lock)(mainloop);
        let opened = (|| {
            loop {
                match (f.pa_context_get_state)(device.context) {
                    CONTEXT_READY => break,
                    CONTEXT_FAILED | CONTEXT_TERMINATED => return Err(format!("PulseAudio: {}", device.error())),
                    _ => (f.pa_threaded_mainloop_wait)(mainloop),
                }
            }
            let spec = SampleSpec { format: SAMPLE_FLOAT32LE, rate: config.sample_rate, channels: channels as u8 };
            let role = config.media_role().unwrap_or("");
            // (stage 21) the device asked to run at a rate: PipeWire's graph switches to the stream's `node.rate`
            // where its allowed rates have it (PulseAudio ignores the property)
            let rate = config.device_rate.map(|r| format!("1/{r}")).unwrap_or_default();
            let props = proplist(
                f,
                &[(c"media.name", &name), (c"media.role", role), (c"media.software", "KompozR"), (c"node.rate", &rate)],
            );
            device.stream =
                (f.pa_stream_new_with_proplist)(device.context, c_name.as_ptr(), &spec, std::ptr::null(), props);
            (f.pa_proplist_free)(props);
            if device.stream.is_null() {
                return Err(format!("PulseAudio: {}", device.error()));
            }
            (f.pa_stream_set_state_callback)(device.stream, Some(stream_state), user.cast());
            (f.pa_stream_set_write_callback)(device.stream, Some(stream_write), user.cast());
            (f.pa_stream_set_moved_callback)(device.stream, Some(stream_moved), user.cast());
            let bytes_per_ms = config.sample_rate as usize * channels * 4 / 1000;
            let attr = BufferAttr {
                maxlength: u32::MAX,
                tlength: (2 * config.device_buffer_ms() as usize * bytes_per_ms) as u32,
                prebuf: u32::MAX,
                minreq: u32::MAX,
                fragsize: u32::MAX,
            };
            let flags =
                STREAM_START_CORKED | STREAM_INTERPOLATE_TIMING | STREAM_AUTO_TIMING_UPDATE | STREAM_ADJUST_LATENCY;
            let sink = sink.as_ref().map_or(std::ptr::null(), |s| s.as_ptr());
            if (f.pa_stream_connect_playback)(device.stream, sink, &attr, flags, std::ptr::null(), std::ptr::null_mut())
                < 0
            {
                return Err(format!("PulseAudio: {}", device.error()));
            }
            loop {
                match (f.pa_stream_get_state)(device.stream) {
                    STREAM_READY => break,
                    STREAM_FAILED | STREAM_TERMINATED => return Err(format!("PulseAudio: {}", device.error())),
                    _ => (f.pa_threaded_mainloop_wait)(mainloop),
                }
            }
            // (stage 21) the sink it plays to, and the rate that sink runs at
            let sink_name = c_text((f.pa_stream_get_device_name)(device.stream));
            if let Some(n) = sink_name.as_ref().and_then(|n| CString::new(n.as_str()).ok()) {
                let mut found = Sinks { f, mainloop, sinks: Vec::new(), done: false };
                let op = (f.pa_context_get_sink_info_by_name)(
                    device.context,
                    n.as_ptr(),
                    Some(sink_found),
                    (&mut found as *mut Sinks).cast(),
                );
                wait_operation(f, mainloop, op);
                if let Some(s) = found.sinks.first() {
                    device.format.device_rate = s.rate;
                }
            }
            *device.state.sink.lock().unwrap_or_else(|e| e.into_inner()) = sink_name;
            Ok(())
        })();
        (f.pa_threaded_mainloop_unlock)(mainloop);
        opened?;
    }
    Ok(Box::new(device))
}

impl OutputDevice for PulseDevice {
    fn set_running(&mut self, running: bool) {
        if self.state.running.swap(running, Ordering::Relaxed) == running {
            return;
        }
        let (f, stream, user) = (self.f, self.stream, self.user);
        self.locked(|| {
            // SAFETY: the live stream, under the loop's lock; the operation let go of at once.
            unsafe {
                let op = (f.pa_stream_cork)(stream, c_int::from(!running), None, std::ptr::null_mut());
                if !op.is_null() {
                    (f.pa_operation_unref)(op);
                }
                // (what the server asked for while it didn't run: answered now)
                if running {
                    let writable = (f.pa_stream_writable_size)(stream);
                    if writable != usize::MAX && writable > 0 {
                        // (`user` lives while the output does; the loop's lock held: its callbacks don't run)
                        fill(&mut *user, stream, writable);
                    }
                }
            }
        });
    }

    fn latency_us(&self) -> i64 {
        self.state.latency_us.load(Ordering::Relaxed)
    }

    fn format(&self) -> OutputFormat {
        let mut format = self.format.clone();
        let sink = self.state.sink.lock().unwrap_or_else(|e| e.into_inner()).clone();
        // (stage 21) a chosen sink's name as it plays there; the default's: none (the stream follows it)
        if format.device.is_some() {
            format.device = sink.clone().or(format.device);
        }
        // (the rate its sink runs at now: PipeWire's graph switches as streams come and go)
        if let Some(name) = sink.and_then(|n| CString::new(n).ok()) {
            let (f, mainloop, context) = (self.f, self.mainloop, self.context);
            let rate = self.locked(|| {
                let mut found = Sinks { f, mainloop, sinks: Vec::new(), done: false };
                // SAFETY: the live context under the loop's lock; `found` lives through the wait.
                unsafe {
                    let op = (f.pa_context_get_sink_info_by_name)(
                        context,
                        name.as_ptr(),
                        Some(sink_found),
                        (&mut found as *mut Sinks).cast(),
                    );
                    wait_operation(f, mainloop, op);
                }
                found.sinks.first().map(|s| s.rate)
            });
            if let Some(rate) = rate {
                format.device_rate = rate;
            }
        }
        format
    }

    fn flush(&mut self) {
        let (f, stream) = (self.f, self.stream);
        self.locked(|| {
            // SAFETY: the live stream, under the loop's lock; the operation let go of at once.
            unsafe {
                let op = (f.pa_stream_flush)(stream, None, std::ptr::null_mut());
                if !op.is_null() {
                    (f.pa_operation_unref)(op);
                }
            }
        });
    }

    fn lost(&self) -> bool {
        self.state.lost.load(Ordering::Relaxed)
    }
}

impl Drop for PulseDevice {
    fn drop(&mut self) {
        let f = self.f;
        // SAFETY: the callbacks cleared and the stream and context let go of under the loop's lock, the loop stopped
        // (its thread joined) and freed, and only then the callbacks' `user`: nothing reaches it after.
        unsafe {
            (f.pa_threaded_mainloop_lock)(self.mainloop);
            if !self.stream.is_null() {
                (f.pa_stream_set_write_callback)(self.stream, None, std::ptr::null_mut());
                (f.pa_stream_set_moved_callback)(self.stream, None, std::ptr::null_mut());
                (f.pa_stream_set_state_callback)(self.stream, None, std::ptr::null_mut());
                (f.pa_stream_disconnect)(self.stream);
                (f.pa_stream_unref)(self.stream);
            }
            if !self.context.is_null() {
                (f.pa_context_set_state_callback)(self.context, None, std::ptr::null_mut());
                (f.pa_context_disconnect)(self.context);
                (f.pa_context_unref)(self.context);
            }
            (f.pa_threaded_mainloop_unlock)(self.mainloop);
            (f.pa_threaded_mainloop_stop)(self.mainloop);
            (f.pa_threaded_mainloop_free)(self.mainloop);
            drop(Box::from_raw(self.user));
        }
    }
}

// ---- (stage 21) The sinks: the outputs listed, the default one, their changes ----

/// A sink as the server tells it.
struct Sink {
    name: String,
    description: String,
    rate: u32,
    channels: u8,
    kind: i32,
}

/// What a sink list's callbacks fill (under the loop's lock).
struct Sinks {
    f: &'static Fns,
    mainloop: *mut c_void,
    sinks: Vec<Sink>,
    done: bool,
}

/// A sink's property (none where it has none).
///
/// # Safety
/// `list` a live property list.
unsafe fn property(f: &Fns, list: *mut c_void, key: &CStr) -> String {
    if list.is_null() {
        return String::new();
    }
    // SAFETY: a live list; the value copied at once.
    unsafe { c_text((f.pa_proplist_gets)(list, key.as_ptr())) }.unwrap_or_default()
}

/// The kind of device a sink is (`AudioDeviceInfo.TYPE_*`), from its properties and its active port.
fn kind_of(bus: &str, form_factor: &str, class: &str, api: &str, profile: &str, port: &str) -> i32 {
    use crate::AudioDeviceInfo as D;
    let port = port.to_ascii_lowercase();
    match bus {
        "bluetooth" if profile.contains("head") || profile.contains("hfp") || profile.contains("hsp") => {
            return D::TYPE_BLUETOOTH_SCO;
        }
        "bluetooth" => return D::TYPE_BLUETOOTH_A2DP,
        "usb" if matches!(form_factor, "headset" | "headphone") => return D::TYPE_USB_HEADSET,
        "usb" => return D::TYPE_USB_DEVICE,
        "network" => return D::TYPE_IP,
        _ => {}
    }
    if matches!(api, "raop" | "rtp" | "roc" | "snapcast") || class == "network" {
        return D::TYPE_IP;
    }
    if port.contains("hdmi") || port.contains("displayport") || form_factor == "tv" {
        return D::TYPE_HDMI;
    }
    if port.contains("headphone") || form_factor == "headphone" {
        return D::TYPE_WIRED_HEADPHONES;
    }
    if port.contains("headset") || form_factor == "headset" {
        return D::TYPE_WIRED_HEADSET;
    }
    if port.contains("spdif") || port.contains("iec958") || port.contains("digital") {
        return D::TYPE_LINE_DIGITAL;
    }
    if port.contains("line") {
        return D::TYPE_LINE_ANALOG;
    }
    if port.contains("speaker") || matches!(form_factor, "internal" | "speaker" | "computer") || bus == "pci" {
        return D::TYPE_BUILTIN_SPEAKER;
    }
    if matches!(class, "abstract" | "filter" | "monitor") {
        return D::TYPE_REMOTE_SUBMIX;
    }
    D::TYPE_UNKNOWN
}

unsafe extern "C" fn sink_found(_context: *mut c_void, info: *const SinkInfo, eol: c_int, user: *mut c_void) {
    // SAFETY: `user` is the caller's `Sinks`, alive until its operation is done (the caller waits for it); the loop's
    // lock held; `info` the server's sink for this call (null at the end).
    unsafe {
        let s = &mut *(user as *mut Sinks);
        if eol != 0 || info.is_null() {
            s.done = true;
            (s.f.pa_threaded_mainloop_signal)(s.mainloop, 0);
            return;
        }
        let i = &*info;
        let props = i.proplist;
        let port = if i.active_port.is_null() { None } else { c_text((*i.active_port).name) };
        let kind = kind_of(
            &property(s.f, props, c"device.bus"),
            &property(s.f, props, c"device.form_factor"),
            &property(s.f, props, c"device.class"),
            &property(s.f, props, c"device.api"),
            &property(s.f, props, c"device.profile.name"),
            &port.unwrap_or_default(),
        );
        s.sinks.push(Sink {
            name: c_text(i.name).unwrap_or_default(),
            description: c_text(i.description).unwrap_or_default(),
            rate: i.sample_spec.rate,
            channels: i.sample_spec.channels,
            kind,
        });
    }
}

/// What the server's information gives: its default sink, its name.
struct Server {
    f: &'static Fns,
    mainloop: *mut c_void,
    default_sink: Option<String>,
    name: String,
    done: bool,
}

unsafe extern "C" fn server_found(_context: *mut c_void, info: *const ServerInfo, user: *mut c_void) {
    // SAFETY: as `sink_found`'s, `user` the caller's `Server`.
    unsafe {
        let s = &mut *(user as *mut Server);
        if !info.is_null() {
            s.default_sink = c_text((*info).default_sink_name);
            s.name = c_text((*info).server_name).unwrap_or_default();
        }
        s.done = true;
        (s.f.pa_threaded_mainloop_signal)(s.mainloop, 0);
    }
}

/// Waits (the loop's lock held) until `op` is done, and lets go of it.
///
/// # Safety
/// The loop's lock held, `op` its context's (or null).
unsafe fn wait_operation(f: &Fns, mainloop: *mut c_void, op: *mut c_void) {
    if op.is_null() {
        return;
    }
    // SAFETY: a live operation; the wait gives the lock back while the loop runs its callbacks.
    unsafe {
        while (f.pa_operation_get_state)(op) == OPERATION_RUNNING {
            (f.pa_threaded_mainloop_wait)(mainloop);
        }
        (f.pa_operation_unref)(op);
    }
}

/// The devices' own connection to the server: a threaded loop and a context, made as the devices are first asked
/// for and kept for the process (made again where the server went).
struct Connection {
    f: &'static Fns,
    mainloop: *mut c_void,
    context: *mut c_void,
}

// SAFETY: as `PulseDevice`'s: the loop's objects used under its lock from any thread.
unsafe impl Send for Connection {}

/// What the context's callbacks reach: the loop to signal, the watches to tell.
struct ConnectionUser {
    f: &'static Fns,
    mainloop: *mut c_void,
    changed: std::sync::Mutex<Option<std::sync::mpsc::Sender<()>>>,
}

// SAFETY: the loop pointer is only used to signal it under its lock (libpulse's threaded loop allows that from its
// callbacks); the rest is a mutex.
unsafe impl Send for ConnectionUser {}
// SAFETY: as above.
unsafe impl Sync for ConnectionUser {}

unsafe extern "C" fn connection_state(_context: *mut c_void, user: *mut c_void) {
    // SAFETY: `user` the connection's, kept for the process; the loop's lock held.
    let u = unsafe { &*(user as *const ConnectionUser) };
    // SAFETY: the loop's own call, its lock held.
    unsafe { (u.f.pa_threaded_mainloop_signal)(u.mainloop, 0) };
}

unsafe extern "C" fn subscribed(_context: *mut c_void, _event: c_int, _index: u32, user: *mut c_void) {
    // SAFETY: as `connection_state`'s; only the sender is touched (the list is read on the watch's thread: no
    // operation can be waited for on the loop's own thread).
    let u = unsafe { &*(user as *const ConnectionUser) };
    if let Some(tx) = u.changed.lock().unwrap_or_else(|e| e.into_inner()).as_ref() {
        let _ = tx.send(());
    }
}

impl Connection {
    /// A connection to the desktop's server, ready.
    fn open() -> Result<(Connection, &'static ConnectionUser), String> {
        let f = &pulse()?.f;
        // SAFETY: as `open`'s: the loop made, the context made and connected, the loop started, waited on under its
        // lock; the callbacks' user leaked: kept for the process, as the connection is.
        unsafe {
            let mainloop = (f.pa_threaded_mainloop_new)();
            if mainloop.is_null() {
                return Err("libpulse: no main loop".into());
            }
            let user: &'static ConnectionUser =
                Box::leak(Box::new(ConnectionUser { f, mainloop, changed: std::sync::Mutex::new(None) }));
            let api = (f.pa_threaded_mainloop_get_api)(mainloop);
            let app = kompoz_platform_sys::system::app_name();
            let c_app = CString::new(if app.is_empty() { "KompozR".to_string() } else { app }).unwrap_or_default();
            let context = (f.pa_context_new_with_proplist)(api, c_app.as_ptr(), std::ptr::null_mut());
            if context.is_null() {
                (f.pa_threaded_mainloop_free)(mainloop);
                return Err("libpulse: no context".into());
            }
            let connection = Connection { f, mainloop, context };
            let u = (user as *const ConnectionUser).cast_mut().cast();
            (f.pa_context_set_state_callback)(context, Some(connection_state), u);
            (f.pa_context_set_subscribe_callback)(context, Some(subscribed), u);
            if (f.pa_context_connect)(context, std::ptr::null(), CONTEXT_NOAUTOSPAWN, std::ptr::null()) < 0 {
                return Err("PulseAudio: no server".into());
            }
            if (f.pa_threaded_mainloop_start)(mainloop) < 0 {
                return Err("libpulse: the main loop didn't start".into());
            }
            (f.pa_threaded_mainloop_lock)(mainloop);
            let ready = loop {
                match (f.pa_context_get_state)(context) {
                    CONTEXT_READY => break true,
                    CONTEXT_FAILED | CONTEXT_TERMINATED => break false,
                    _ => (f.pa_threaded_mainloop_wait)(mainloop),
                }
            };
            if ready {
                let op = (f.pa_context_subscribe)(
                    context,
                    SUBSCRIPTION_MASK_SINK | SUBSCRIPTION_MASK_SERVER | SUBSCRIPTION_MASK_CARD,
                    None,
                    std::ptr::null_mut(),
                );
                if !op.is_null() {
                    (f.pa_operation_unref)(op);
                }
            }
            (f.pa_threaded_mainloop_unlock)(mainloop);
            if !ready {
                return Err("PulseAudio: no server".into());
            }
            Ok((connection, user))
        }
    }

    fn alive(&self) -> bool {
        // SAFETY: a live context (its state read under the loop's lock).
        unsafe {
            (self.f.pa_threaded_mainloop_lock)(self.mainloop);
            let state = (self.f.pa_context_get_state)(self.context);
            (self.f.pa_threaded_mainloop_unlock)(self.mainloop);
            state == CONTEXT_READY
        }
    }

    /// The server's sinks, its default one's name and the server's name.
    fn sinks(&self) -> (Vec<Sink>, Option<String>, String) {
        let (f, mainloop) = (self.f, self.mainloop);
        let mut server = Server { f, mainloop, default_sink: None, name: String::new(), done: false };
        let mut sinks = Sinks { f, mainloop, sinks: Vec::new(), done: false };
        // SAFETY: the operations' users live through the waits below, under the loop's lock.
        unsafe {
            (f.pa_threaded_mainloop_lock)(mainloop);
            let op =
                (f.pa_context_get_server_info)(self.context, Some(server_found), (&mut server as *mut Server).cast());
            wait_operation(f, mainloop, op);
            let op =
                (f.pa_context_get_sink_info_list)(self.context, Some(sink_found), (&mut sinks as *mut Sinks).cast());
            wait_operation(f, mainloop, op);
            (f.pa_threaded_mainloop_unlock)(mainloop);
        }
        let _ = (server.done, sinks.done);
        (sinks.sinks, server.default_sink, server.name)
    }
}

/// Linux's devices: PulseAudio's sinks (PipeWire's pulse server's).
pub(crate) struct PulseDevices {
    connection: std::sync::Mutex<Option<(Connection, &'static ConnectionUser)>>,
    /// The server is PipeWire's (its graph switches rates).
    pipewire: AtomicBool,
}

impl PulseDevices {
    pub(crate) fn new() -> PulseDevices {
        PulseDevices { connection: std::sync::Mutex::new(None), pipewire: AtomicBool::new(false) }
    }

    /// The sinks (connecting first, or again where the server went).
    fn read(&self) -> Option<(Vec<Sink>, Option<String>)> {
        let mut c = self.connection.lock().unwrap_or_else(|e| e.into_inner());
        if c.as_ref().is_some_and(|(c, _)| !c.alive()) {
            // (the server went: a new connection; the old one's objects are left to the process, its loop stopped)
            if let Some((old, _)) = c.take() {
                // SAFETY: the loop stopped (its thread joined); the context and loop aren't used again.
                unsafe { (old.f.pa_threaded_mainloop_stop)(old.mainloop) };
            }
        }
        if c.is_none() {
            *c = Connection::open().ok();
        }
        let (connection, _) = c.as_ref()?;
        let (sinks, default, server) = connection.sinks();
        self.pipewire.store(server.contains("PipeWire"), Ordering::Relaxed);
        Some((sinks, default))
    }
}

/// A watch: its thread reads the sinks again as the server tells a change (a burst told once).
struct PulseWatch {
    stop: Option<std::sync::mpsc::Sender<()>>,
    thread: Option<std::thread::JoinHandle<()>>,
    user: &'static ConnectionUser,
}

impl crate::AudioDevicesWatch for PulseWatch {}

impl Drop for PulseWatch {
    fn drop(&mut self) {
        self.user.changed.lock().unwrap_or_else(|e| e.into_inner()).take();
        self.stop.take();
        if let Some(t) = self.thread.take() {
            let _ = t.join();
        }
    }
}

impl crate::PlatformAudioDevices for PulseDevices {
    fn output_devices(&self) -> Vec<crate::AudioDeviceInfo> {
        let Some((sinks, default)) = self.read() else { return Vec::new() };
        sinks
            .into_iter()
            .map(|s| {
                let rates = if s.rate > 0 { vec![s.rate as i32] } else { Vec::new() };
                crate::AudioDeviceInfo::output(&s.name, &s.description, s.kind)
                    .with_sample_rates(rates)
                    .with_channel_counts(vec![i32::from(s.channels)])
                    .with_default(default.as_deref() == Some(s.name.as_str()))
            })
            .collect()
    }

    fn watch(&self, changed: crate::AudioDevicesChanged) -> Option<Box<dyn crate::AudioDevicesWatch>> {
        self.read()?;
        let user = self.connection.lock().unwrap_or_else(|e| e.into_inner()).as_ref()?.1;
        let (tx, rx) = std::sync::mpsc::channel::<()>();
        let (stop_tx, stop_rx) = std::sync::mpsc::channel::<()>();
        *user.changed.lock().unwrap_or_else(|e| e.into_inner()) = Some(tx);
        let thread = std::thread::Builder::new()
            .name("kompoz-audio-devices".into())
            .spawn(move || {
                use std::sync::mpsc::RecvTimeoutError;
                loop {
                    match rx.recv_timeout(std::time::Duration::from_millis(200)) {
                        Ok(()) => {
                            // (the rest of a burst: one read for it)
                            std::thread::sleep(std::time::Duration::from_millis(30));
                            while rx.try_recv().is_ok() {}
                            changed();
                        }
                        Err(RecvTimeoutError::Disconnected) => return,
                        Err(RecvTimeoutError::Timeout) => {}
                    }
                    if !matches!(stop_rx.try_recv(), Err(std::sync::mpsc::TryRecvError::Empty)) {
                        return;
                    }
                }
            })
            .ok()?;
        Some(Box::new(PulseWatch { stop: Some(stop_tx), thread: Some(thread), user }))
    }

    fn supports(&self, feature: crate::AudioOutputFeature) -> bool {
        use crate::AudioOutputFeature as F;
        match feature {
            F::DeviceList | F::DeviceSelection | F::DeviceChanges => pulse().is_ok(),
            // (PipeWire's graph runs at a stream's `node.rate` where its allowed rates have it)
            F::NativeSampleRate => {
                if self.connection.lock().unwrap_or_else(|e| e.into_inner()).is_none() {
                    let _ = self.read();
                }
                self.pipewire.load(Ordering::Relaxed)
            }
            F::HighBitDepth | F::ExclusiveMode | F::BitPerfect | F::OutputPicker => false,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A stream opened on the desktop's server and closed, never started (it plays nothing: no sample is written to
    /// a corked stream); skipped without libpulse or a server.
    #[test]
    fn a_stream_opens_corked_and_closes() {
        let mut config = OutputConfig::new(48_000, 1);
        config.name = "KompozR test (silent)".into();
        let render: Render = Box::new(|out, _| {
            out.fill(0.0);
            0
        });
        let device = match open(&config, render) {
            Ok(d) => d,
            Err(e) => return println!("skipped: {e}"),
        };
        assert_eq!((device.format().sample_rate, device.format().channels), (48_000, 1));
        assert!(!device.lost());
        drop(device);
    }
}
