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
use std::sync::{Arc, OnceLock};
use std::sync::atomic::{AtomicBool, AtomicI64, Ordering};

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

struct Pulse {
    _lib: Library,
    f: Fns,
}

/// libpulse, loaded once (kept for the process: its functions are held by the outputs).
fn pulse() -> Result<&'static Pulse, String> {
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
    let sink = std::env::var("KOMPOZ_AUDIO_SINK").ok().filter(|s| !s.is_empty()).and_then(|s| CString::new(s).ok());
    // SAFETY: a new threaded loop, checked.
    let mainloop = unsafe { (f.pa_threaded_mainloop_new)() };
    if mainloop.is_null() {
        return Err("libpulse: no main loop".into());
    }
    let state = Arc::new(State::default());
    let user = Box::into_raw(Box::new(User {
        f,
        mainloop,
        render,
        samples: Vec::new(),
        channels,
        state: Arc::clone(&state),
    }));
    let mut device = PulseDevice {
        f,
        mainloop,
        context: std::ptr::null_mut(),
        stream: std::ptr::null_mut(),
        user,
        state,
        format: OutputFormat { sample_rate: config.sample_rate, channels },
    };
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
            let props =
                proplist(f, &[(c"media.name", &name), (c"media.role", role), (c"media.software", "KompozR")]);
            device.stream =
                (f.pa_stream_new_with_proplist)(device.context, c_name.as_ptr(), &spec, std::ptr::null(), props);
            (f.pa_proplist_free)(props);
            if device.stream.is_null() {
                return Err(format!("PulseAudio: {}", device.error()));
            }
            (f.pa_stream_set_state_callback)(device.stream, Some(stream_state), user.cast());
            (f.pa_stream_set_write_callback)(device.stream, Some(stream_write), user.cast());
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
                    STREAM_READY => break Ok(()),
                    STREAM_FAILED | STREAM_TERMINATED => break Err(format!("PulseAudio: {}", device.error())),
                    _ => (f.pa_threaded_mainloop_wait)(mainloop),
                }
            }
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
        self.format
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
        assert_eq!(device.format(), OutputFormat { sample_rate: 48_000, channels: 1 });
        assert!(!device.lost());
        drop(device);
    }
}
