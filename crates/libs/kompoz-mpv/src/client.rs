//! An mpv instance (libmpv's `mpv_handle`, [`Mpv`]): its options, properties and commands, its events
//! ([`MpvEvent`]), its errors ([`MpvError`]). Thread-safe as libmpv's client API is; dropped (its last clone), the
//! instance is terminated and destroyed.

use crate::ffi::{self, Api, mpv_handle};
use crate::node::{CNode, MpvNode, node_of, string_of, value_of};
use kompoz_runtime::KotlinProperties;
use std::ffi::{CString, c_char, c_int, c_void};
use std::fmt;
use std::sync::Arc;

/// What went wrong with mpv.
///
/// Kotlin: `MpvError`
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum MpvError {
    /// libmpv can't be used here: not installed, too old, turned off (`KOMPOZ_NO_MPV`) or a platform without it;
    /// `message` says which.
    ///
    /// Kotlin: `MpvError.Unavailable(message: String)`
    Unavailable { message: String },
    /// A call of libmpv's failed: its error code (client.h's `mpv_error`, negative) and its text.
    ///
    /// Kotlin: `MpvError.Api(code: Int, message: String)`
    Api { code: i32, message: String },
    /// An argument libmpv can't be given (a NUL inside a string).
    ///
    /// Kotlin: `MpvError.InvalidArgument(message: String)`
    InvalidArgument { message: String },
}

impl MpvError {
    /// What went wrong, in words.
    pub fn message(&self) -> String {
        match self {
            MpvError::Unavailable { message } | MpvError::InvalidArgument { message } => message.clone(),
            MpvError::Api { code, message } => format!("{message} ({code})"),
        }
    }

    /// libmpv's error code (`MPV_ERROR_*`), none for the others.
    pub fn code(&self) -> Option<i32> {
        match self {
            MpvError::Api { code, .. } => Some(*code),
            _ => None,
        }
    }
}

impl fmt::Display for MpvError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.message())
    }
}

impl std::error::Error for MpvError {}

/// Which event an [`MpvEvent`] is (client.h's `mpv_event_id`).
///
/// Kotlin: `MpvEventKind`
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Default)]
pub enum MpvEventKind {
    /// mpv is quitting (its `quit` command): the instance does nothing more.
    #[default]
    Shutdown,
    /// A message of mpv's log (asked for: [`Mpv::request_log_messages`]): `name` its module, `text` it, `level` how
    /// grave.
    LogMessage,
    /// A file starts loading (`id`: its playlist entry's id).
    StartFile,
    /// A file ended (`reason` why; `error` what went wrong, when it failed; `id` its playlist entry's id).
    EndFile,
    /// A file was loaded and playback starts.
    FileLoaded,
    /// Nothing plays (no file, or the playlist is done and `idle` keeps mpv on).
    Idle,
    /// A message from mpv's scripts or its `script-message` command (`args`).
    ClientMessage,
    /// The video's output changed (its size, its format).
    VideoReconfig,
    /// The audio's output changed.
    AudioReconfig,
    /// A seek started.
    Seek,
    /// Playback goes on after a seek, or after a file's start.
    PlaybackRestart,
    /// An observed property changed: `name` and its `value`.
    PropertyChange,
    /// An asynchronous command finished: `id` the request's, `value` its result or `error` why it failed.
    CommandReply,
    /// A hook added with [`Mpv::hook_add`] runs: `name` and its `id` (go on with [`Mpv::hook_continue`]).
    Hook,
    /// Events were lost (the queue was full).
    QueueOverflow,
    /// An event KompozR doesn't know (a newer mpv's): `id` its number.
    Other,
}

/// Why a file ended (client.h's `mpv_end_file_reason`).
///
/// Kotlin: `MpvEndFileReason`
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Default)]
pub enum MpvEndFileReason {
    /// It played to its end.
    #[default]
    Eof,
    /// Stopped: another file loaded, the playlist moved on, `stop`.
    Stop,
    /// mpv quit.
    Quit,
    /// It failed (the event's `error` says why).
    Error,
    /// It was a playlist, its entries loaded in its place.
    Redirect,
}

/// An event of mpv's (client.h's `mpv_event`, its data flattened): `kind` says which and which of the fields it
/// fills (the others empty).
///
/// Kotlin: `MpvEvent`
#[derive(Clone, Debug, PartialEq, Default, KotlinProperties)]
pub struct MpvEvent {
    pub kind: MpvEventKind,
    /// A changed property's name, a hook's, a log message's module.
    pub name: String,
    /// A changed property's value, a command's result.
    pub value: MpvNode,
    /// A request's id (a command's, a hook's), a playlist entry's, an unknown event's number.
    pub id: i64,
    /// Why a file ended.
    pub reason: MpvEndFileReason,
    /// What went wrong (a file that failed, a command that did).
    pub error: Option<MpvError>,
    /// A log message's text.
    pub text: String,
    /// A log message's level (`error`, `warn`, `info`, `v`, `debug`, `trace`).
    pub level: String,
    /// A client message's arguments.
    pub args: Vec<String>,
}

/// The instance: its handle, and the table it is called through.
pub(crate) struct Client {
    pub api: &'static Api,
    pub handle: *mut mpv_handle,
}

// SAFETY: libmpv's client API may be called from any thread on one handle (client.h: "thread-safe"), but
// mpv_wait_event, which only the state's pump calls.
unsafe impl Send for Client {}
// SAFETY: as above.
unsafe impl Sync for Client {}

impl Drop for Client {
    fn drop(&mut self) {
        // SAFETY: the handle, destroyed once (after every render context of it: they hold a clone).
        unsafe { (self.api.terminate_destroy)(self.handle) };
    }
}

/// An mpv instance (libmpv's `mpv_handle`, initialized): what a [`MpvPlayerState`](crate::MpvPlayerState) plays
/// with, its own API for what the state's doesn't say — any option, property or command of mpv's (its manual's
/// "Properties", "List of Input Commands"). Cheap to clone (the same instance); thread-safe.
///
/// Kotlin: `Mpv`
#[derive(Clone)]
pub struct Mpv {
    pub(crate) client: Arc<Client>,
}

impl PartialEq for Mpv {
    fn eq(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.client, &other.client)
    }
}

impl fmt::Debug for Mpv {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "Mpv({:p})", self.client.handle)
    }
}

/// The option mpv reports its sound to the sound system under (PipeWire's and PulseAudio's `application.name`, the
/// mixer's entry; "mpv" by mpv's default), which every instance starts with set to the app's name.
pub(crate) const AUDIO_CLIENT_NAME: &str = "audio-client-name";

fn c_string(s: &str) -> Result<CString, MpvError> {
    CString::new(s).map_err(|_| MpvError::InvalidArgument { message: format!("a NUL inside {s:?}") })
}

impl Mpv {
    /// A new instance through libmpv (loaded the first time), `options` set before it starts (mpv's options:
    /// `("hwdec", "auto-safe")`, `("ytdl", "no")`; also any of its configuration files' settings), then started.
    /// Before them it is given the app's name as the name it reports to the sound system (`audio-client-name`:
    /// what PipeWire's, PulseAudio's and the desktops' mixers list its sound by, mpv's own "mpv" otherwise;
    /// `kompoz_platform_sys::system::app_name`); an `audio-client-name` of `options` wins.
    pub fn new(options: &[(&str, &str)]) -> Result<Mpv, MpvError> {
        let api = ffi::load().map_err(|message| MpvError::Unavailable { message })?;
        Mpv::with_api(api, options)
    }

    /// The same through `api` (a test's fake mpv).
    pub(crate) fn with_api(api: &'static Api, options: &[(&str, &str)]) -> Result<Mpv, MpvError> {
        // SAFETY: libmpv's constructor.
        let handle = unsafe { (api.create)() };
        if handle.is_null() {
            return Err(MpvError::Api { code: ffi::MPV_ERROR_NOMEM, message: "mpv_create failed".into() });
        }
        let mpv = Mpv { client: Arc::new(Client { api, handle }) };
        // (the instance's start: the app's name for the mixers first, the caller's options after it)
        mpv.set_option(AUDIO_CLIENT_NAME, &kompoz_platform_sys::system::app_name())?;
        for (name, value) in options {
            mpv.set_option(name, value)?;
        }
        // SAFETY: a handle made above, not initialized yet.
        mpv.check(unsafe { (api.initialize)(handle) })?;
        Ok(mpv)
    }

    pub(crate) fn api(&self) -> &'static Api {
        self.client.api
    }

    pub(crate) fn handle(&self) -> *mut mpv_handle {
        self.client.handle
    }

    /// libmpv's client API version (`major << 16 | minor`).
    #[allow(clippy::unnecessary_cast)] // (C's unsigned long: 32 bits on Windows)
    pub fn client_api_version(&self) -> u64 {
        // SAFETY: no arguments.
        unsafe { (self.api().client_api_version)() as u64 }
    }

    fn error(&self, code: c_int) -> MpvError {
        // SAFETY: error_string gives a static string of libmpv's for any code.
        let message = unsafe { string_of((self.api().error_string)(code)) };
        MpvError::Api { code, message }
    }

    pub(crate) fn check(&self, code: c_int) -> Result<(), MpvError> {
        if code < 0 { Err(self.error(code)) } else { Ok(()) }
    }

    /// Sets an option before the instance starts (`mpv_set_option_string`), as the command line's `--name=value`.
    fn set_option(&self, name: &str, value: &str) -> Result<(), MpvError> {
        let (n, v) = (c_string(name)?, c_string(value)?);
        // SAFETY: a live handle and NUL-terminated strings.
        self.check(unsafe { (self.api().set_option_string)(self.handle(), n.as_ptr(), v.as_ptr()) })
    }

    /// Sets a property (or an option, at run time) to `value` (`mpv_set_property` of a node):
    /// `set_property("volume", 50.0)`, `set_property("pause", true)`.
    ///
    /// Kotlin: `setProperty(name: String, value: MpvNode)`
    pub fn set_property(&self, name: &str, value: impl Into<MpvNode>) -> Result<(), MpvError> {
        let n = c_string(name)?;
        let mut node = CNode::new(&value.into()).map_err(|message| MpvError::InvalidArgument { message })?;
        let data: *mut ffi::mpv_node = &mut node.root;
        // SAFETY: a live handle, a NUL-terminated name, a node tree alive for the call (libmpv copies it).
        self.check(unsafe { (self.api().set_property)(self.handle(), n.as_ptr(), ffi::MPV_FORMAT_NODE, data.cast()) })
    }

    /// Sets a property without waiting for mpv (`mpv_set_property_async`): what a render thread may call (mpv's
    /// core may be waiting for it to draw — a synchronous call there would never return). Its reply is an event
    /// (`SetPropertyReply`, `reply` its id; 0: none looked for).
    pub(crate) fn set_property_async(&self, reply: u64, name: &str, value: impl Into<MpvNode>) -> Result<(), MpvError> {
        let n = c_string(name)?;
        let mut node = CNode::new(&value.into()).map_err(|message| MpvError::InvalidArgument { message })?;
        let data: *mut ffi::mpv_node = &mut node.root;
        // SAFETY: a live handle, a NUL-terminated name, a node tree alive for the call (libmpv copies it at once).
        self.check(unsafe {
            (self.api().set_property_async)(self.handle(), reply, n.as_ptr(), ffi::MPV_FORMAT_NODE, data.cast())
        })
    }

    /// Sets a property from its text, as mpv's command line writes it (`mpv_set_property_string`):
    /// `set_property_string("sub-delay", "0.5")`.
    pub fn set_property_string(&self, name: &str, value: &str) -> Result<(), MpvError> {
        let (n, v) = (c_string(name)?, c_string(value)?);
        // SAFETY: a live handle and NUL-terminated strings.
        self.check(unsafe { (self.api().set_property_string)(self.handle(), n.as_ptr(), v.as_ptr()) })
    }

    /// A property's value (`mpv_get_property` as a node): `get_property("track-list")`.
    pub fn get_property(&self, name: &str) -> Result<MpvNode, MpvError> {
        let n = c_string(name)?;
        let mut node = ffi::mpv_node::NONE;
        let data: *mut ffi::mpv_node = &mut node;
        // SAFETY: a live handle, a NUL-terminated name, a node to fill.
        self.check(unsafe { (self.api().get_property)(self.handle(), n.as_ptr(), ffi::MPV_FORMAT_NODE, data.cast()) })?;
        // SAFETY: the tree libmpv filled, copied out, then freed by libmpv as client.h asks.
        unsafe {
            let value = node_of(&node);
            (self.api().free_node_contents)(&mut node);
            Ok(value)
        }
    }

    /// A property's value as text (`mpv_get_property_string`'s: what `get_property` gives, written as mpv writes it).
    pub fn get_property_string(&self, name: &str) -> Result<String, MpvError> {
        let n = c_string(name)?;
        let mut s: *mut c_char = std::ptr::null_mut();
        let data: *mut *mut c_char = &mut s;
        // SAFETY: a live handle, a NUL-terminated name, a `char *` to fill.
        self.check(unsafe {
            (self.api().get_property)(self.handle(), n.as_ptr(), ffi::MPV_FORMAT_STRING, data.cast())
        })?;
        // SAFETY: the string libmpv gave, copied out, then freed with mpv_free.
        unsafe {
            let value = string_of(s);
            (self.api().free)(s.cast());
            Ok(value)
        }
    }

    /// Runs a command of mpv's input commands, its arguments as strings (`mpv_command`):
    /// `command(&["loadfile", "movie.mkv", "append-play"])`, `command(&["seek", "10", "relative"])`.
    pub fn command(&self, args: &[&str]) -> Result<(), MpvError> {
        let owned: Vec<CString> = args.iter().map(|a| c_string(a)).collect::<Result<_, _>>()?;
        let mut ptrs: Vec<*const c_char> =
            owned.iter().map(|s| s.as_ptr()).chain(std::iter::once(std::ptr::null())).collect();
        // SAFETY: a live handle and a NULL-terminated array of NUL-terminated strings alive for the call.
        self.check(unsafe { (self.api().command)(self.handle(), ptrs.as_mut_ptr()) })
    }

    /// Runs a command given as a node — an array of its name and arguments, or a map of its named arguments
    /// (`{"name": "seek", "target": 10.0}`) — and gives its result (`mpv_command_node`).
    pub fn command_node(&self, args: MpvNode) -> Result<MpvNode, MpvError> {
        let mut node = CNode::new(&args).map_err(|message| MpvError::InvalidArgument { message })?;
        let mut result = ffi::mpv_node::NONE;
        // SAFETY: a live handle, a node tree alive for the call, a node to fill.
        self.check(unsafe { (self.api().command_node)(self.handle(), &mut node.root, &mut result) })?;
        // SAFETY: the result libmpv filled, copied out, then freed by libmpv.
        unsafe {
            let value = node_of(&result);
            (self.api().free_node_contents)(&mut result);
            Ok(value)
        }
    }

    /// Starts a command as [`command_node`](Self::command_node) does without waiting for it (`mpv_command_node_async`):
    /// its result comes as a [`MpvEventKind::CommandReply`] event of `id`.
    pub(crate) fn command_node_async(&self, id: u64, args: &MpvNode) -> Result<(), MpvError> {
        let mut node = CNode::new(args).map_err(|message| MpvError::InvalidArgument { message })?;
        // SAFETY: a live handle and a node tree alive for the call (libmpv copies it).
        self.check(unsafe { (self.api().command_node_async)(self.handle(), id, &mut node.root) })
    }

    /// Observes a property: its changes come as [`MpvEventKind::PropertyChange`] events with `id`.
    pub(crate) fn observe_property(&self, id: u64, name: &str) -> Result<(), MpvError> {
        let n = c_string(name)?;
        // SAFETY: a live handle and a NUL-terminated name.
        self.check(unsafe { (self.api().observe_property)(self.handle(), id, n.as_ptr(), ffi::MPV_FORMAT_NODE) })
    }

    /// Asks for mpv's log messages from `level` on (`no` for none, `error`, `warn`, `info`, `v`, `debug`, `trace`):
    /// they come as [`MpvEventKind::LogMessage`] events.
    pub fn request_log_messages(&self, level: &str) -> Result<(), MpvError> {
        let l = c_string(level)?;
        // SAFETY: a live handle and a NUL-terminated level.
        self.check(unsafe { (self.api().request_log_messages)(self.handle(), l.as_ptr()) })
    }

    /// Adds a hook of mpv's (`on_load`, `on_preloaded`, `on_unload`…; its manual's "Hooks"), `priority` its order
    /// among others: when it runs a [`MpvEventKind::Hook`] event comes, and mpv waits for
    /// [`hook_continue`](Self::hook_continue) of its `id`. `reply` tells this hook's events apart.
    pub fn hook_add(&self, reply: u64, name: &str, priority: i32) -> Result<(), MpvError> {
        let n = c_string(name)?;
        // SAFETY: a live handle and a NUL-terminated name.
        self.check(unsafe { (self.api().hook_add)(self.handle(), reply, n.as_ptr(), priority) })
    }

    /// Lets mpv go on after a hook's event of `id`.
    pub fn hook_continue(&self, id: u64) -> Result<(), MpvError> {
        // SAFETY: a live handle.
        self.check(unsafe { (self.api().hook_continue)(self.handle(), id) })
    }

    /// The next event, waiting up to `timeout` seconds (0: not at all), none when none came (`mpv_wait_event`). One
    /// thread only may wait: the state's pump.
    pub(crate) fn wait_event(&self, timeout: f64) -> Option<MpvEvent> {
        // SAFETY: a live handle; the event is libmpv's until the next call, read at once.
        let raw = unsafe { (self.api().wait_event)(self.handle(), timeout) };
        // SAFETY: as above.
        unsafe { event_of(self.api(), raw) }
    }

    /// Calls `callback` (on one of mpv's threads; it must not call mpv) whenever events wait
    /// (`mpv_set_wakeup_callback`); none: no more.
    pub(crate) fn set_wakeup(&self, callback: Option<Arc<dyn Fn() + Send + Sync>>) {
        type Slot = Arc<dyn Fn() + Send + Sync>;
        unsafe extern "C" fn trampoline(data: *mut c_void) {
            // SAFETY: the box this module leaked for the callback, alive while it is set (see below).
            let f = unsafe { &*(data as *const Slot) };
            f();
        }
        // The callback's box lives as long as the instance (a wakeup may come until it is destroyed): leaked into
        // the instance's slot, the previous one kept too (a few bytes each time it is set).
        match callback {
            Some(f) => {
                let data = Box::into_raw(Box::new(f)) as *mut c_void;
                WAKEUPS.lock().push(WakeupBox(data));
                // SAFETY: a live handle; `data` outlives it (never freed while the process lives).
                unsafe { (self.api().set_wakeup_callback)(self.handle(), Some(trampoline), data) };
            }
            // SAFETY: a live handle.
            None => unsafe { (self.api().set_wakeup_callback)(self.handle(), None, std::ptr::null_mut()) },
        }
    }
}

/// A wakeup callback's box (never freed: libmpv may call it until its instance is destroyed, on its own thread).
struct WakeupBox(#[allow(dead_code)] *mut c_void);
// SAFETY: a pointer to a `Send + Sync` closure's box.
unsafe impl Send for WakeupBox {}
static WAKEUPS: parking_lot::Mutex<Vec<WakeupBox>> = parking_lot::Mutex::new(Vec::new());

/// The event libmpv gave (its data copied out); none for `MPV_EVENT_NONE`.
///
/// # Safety
/// `raw` null or libmpv's event, alive for the call.
pub(crate) unsafe fn event_of(api: &Api, raw: *const ffi::mpv_event) -> Option<MpvEvent> {
    if raw.is_null() {
        return None;
    }
    // SAFETY: as the caller says; each event's data is the struct client.h gives it.
    unsafe {
        let raw = &*raw;
        let mut e = MpvEvent { id: raw.reply_userdata as i64, ..MpvEvent::default() };
        let failed =
            |code: c_int| (code < 0).then(|| MpvError::Api { code, message: string_of((api.error_string)(code)) });
        e.kind = match raw.event_id {
            ffi::MPV_EVENT_NONE => return None,
            ffi::MPV_EVENT_SHUTDOWN => MpvEventKind::Shutdown,
            ffi::MPV_EVENT_LOG_MESSAGE => {
                if let Some(m) = (raw.data as *const ffi::mpv_event_log_message).as_ref() {
                    e.name = string_of(m.prefix);
                    e.level = string_of(m.level);
                    e.text = string_of(m.text);
                }
                MpvEventKind::LogMessage
            }
            ffi::MPV_EVENT_START_FILE => {
                if let Some(s) = (raw.data as *const ffi::mpv_event_start_file).as_ref() {
                    e.id = s.playlist_entry_id;
                }
                MpvEventKind::StartFile
            }
            ffi::MPV_EVENT_END_FILE => {
                if let Some(s) = (raw.data as *const ffi::mpv_event_end_file).as_ref() {
                    e.reason = match s.reason {
                        ffi::MPV_END_FILE_REASON_STOP => MpvEndFileReason::Stop,
                        ffi::MPV_END_FILE_REASON_QUIT => MpvEndFileReason::Quit,
                        ffi::MPV_END_FILE_REASON_ERROR => MpvEndFileReason::Error,
                        ffi::MPV_END_FILE_REASON_REDIRECT => MpvEndFileReason::Redirect,
                        _ => MpvEndFileReason::Eof,
                    };
                    e.error = if s.reason == ffi::MPV_END_FILE_REASON_ERROR { failed(s.error) } else { None };
                    e.id = s.playlist_entry_id;
                }
                MpvEventKind::EndFile
            }
            ffi::MPV_EVENT_FILE_LOADED => MpvEventKind::FileLoaded,
            ffi::MPV_EVENT_IDLE => MpvEventKind::Idle,
            ffi::MPV_EVENT_CLIENT_MESSAGE => {
                if let Some(m) = (raw.data as *const ffi::mpv_event_client_message).as_ref()
                    && !m.args.is_null()
                {
                    let args = std::slice::from_raw_parts(m.args, m.num_args.max(0) as usize);
                    e.args = args.iter().map(|a| string_of(*a)).collect();
                }
                MpvEventKind::ClientMessage
            }
            ffi::MPV_EVENT_VIDEO_RECONFIG => MpvEventKind::VideoReconfig,
            ffi::MPV_EVENT_AUDIO_RECONFIG => MpvEventKind::AudioReconfig,
            ffi::MPV_EVENT_SEEK => MpvEventKind::Seek,
            ffi::MPV_EVENT_PLAYBACK_RESTART => MpvEventKind::PlaybackRestart,
            ffi::MPV_EVENT_PROPERTY_CHANGE => {
                if let Some(p) = (raw.data as *const ffi::mpv_event_property).as_ref() {
                    e.name = string_of(p.name);
                    e.value = value_of(p.format, p.data);
                }
                MpvEventKind::PropertyChange
            }
            ffi::MPV_EVENT_COMMAND_REPLY => {
                e.error = failed(raw.error);
                if let Some(c) = (raw.data as *const ffi::mpv_event_command).as_ref() {
                    e.value = node_of(&c.result);
                }
                MpvEventKind::CommandReply
            }
            ffi::MPV_EVENT_HOOK => {
                if let Some(h) = (raw.data as *const ffi::mpv_event_hook).as_ref() {
                    e.name = string_of(h.name);
                    e.id = h.id as i64;
                }
                MpvEventKind::Hook
            }
            ffi::MPV_EVENT_QUEUE_OVERFLOW => MpvEventKind::QueueOverflow,
            other => {
                e.id = other.into();
                MpvEventKind::Other
            }
        };
        Some(e)
    }
}
