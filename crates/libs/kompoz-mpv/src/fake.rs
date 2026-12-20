//! (tests) A fake mpv: libmpv's function table ([`API`]) over an instance of the test's — properties kept as
//! given, a few commands played as mpv plays them (`loadfile`, `seek`, `cycle pause`, `stop`, `quit`), observed
//! properties and events queued as mpv queues them, the wakeup callback called as mpv calls it, and a render
//! context of the software API filling its frames with one colour. What the crate does with mpv, tested without
//! libmpv.

#![allow(clippy::missing_safety_doc)]

use crate::ffi::{self, Api, mpv_event, mpv_handle, mpv_node, mpv_render_context, mpv_render_param};
use crate::node::{CNode, MpvNode, node_of, string_of};
use parking_lot::{Mutex, MutexGuard};
use std::collections::{HashMap, VecDeque};
use std::ffi::{CStr, CString, c_char, c_double, c_int, c_ulong, c_void};

/// An event waiting, as the test's mpv makes it.
enum Pending {
    Plain(c_int),
    Property { reply: u64, name: String, value: MpvNode },
    StartFile,
    EndFile { reason: c_int, error: c_int },
    CommandReply { reply: u64, error: c_int, result: MpvNode },
    SetPropertyReply { reply: u64, error: c_int },
    Shutdown,
}

/// What the last event given points to (kept until the next wait).
#[derive(Default)]
struct Held {
    event: Option<Box<mpv_event>>,
    name: Option<CString>,
    node: Option<Box<CNode>>,
    property: Option<Box<ffi::mpv_event_property>>,
    start: Option<Box<ffi::mpv_event_start_file>>,
    end: Option<Box<ffi::mpv_event_end_file>>,
    command: Option<Box<ffi::mpv_event_command>>,
}

pub(crate) struct Render {
    pub api_type: String,
    update: Option<(unsafe extern "C" fn(*mut c_void), usize)>,
    pub frame_due: bool,
    pub renders: u32,
    pub swaps: u32,
}

/// The test's mpv instance.
#[derive(Default)]
pub(crate) struct Fake {
    pub options: Vec<(String, String)>,
    pub initialized: bool,
    pub props: HashMap<String, MpvNode>,
    pub observed: Vec<(u64, String)>,
    pub commands: Vec<Vec<String>>,
    queue: VecDeque<Pending>,
    held: Held,
    wakeup: Option<(unsafe extern "C" fn(*mut c_void), usize)>,
    pub render: Option<Box<Render>>,
    /// Trees given by get_property (freed with the instance).
    given: Vec<CNode>,
}

struct Handle(Mutex<Fake>);

/// The fake instance behind a handle.
pub(crate) fn fake(handle: *mut mpv_handle) -> MutexGuard<'static, Fake> {
    // SAFETY: a handle `create` made, alive while the test's Mpv is.
    unsafe { &*(handle as *const Handle) }.0.lock()
}

impl Fake {
    fn notify(&mut self, name: &str) {
        let value = self.props.get(name).cloned().unwrap_or_default();
        for (id, observed) in &self.observed {
            if observed == name {
                self.queue.push_back(Pending::Property { reply: *id, name: name.to_string(), value: value.clone() });
            }
        }
    }

    fn set(&mut self, name: &str, value: MpvNode) {
        self.props.insert(name.to_string(), value);
        self.notify(name);
    }

    fn frame_due(&mut self) {
        if let Some(r) = self.render.as_mut() {
            r.frame_due = true;
        }
    }

    /// Runs a command as mpv would (what it changes, the events it queues): its error code and result.
    fn run(&mut self, args: &[String]) -> (c_int, MpvNode) {
        self.commands.push(args.to_vec());
        let arg = |i: usize| args.get(i).map(String::as_str).unwrap_or("");
        match arg(0) {
            "loadfile" => {
                let url = arg(1).to_string();
                self.queue.push_back(Pending::StartFile);
                if url.contains("missing") {
                    self.queue.push_back(Pending::EndFile {
                        reason: ffi::MPV_END_FILE_REASON_ERROR,
                        error: ffi::MPV_ERROR_LOADING_FAILED,
                    });
                    self.set("idle-active", MpvNode::Flag(true));
                    return (0, MpvNode::None);
                }
                let title = url.rsplit('/').next().unwrap_or_default().to_string();
                self.set("path", MpvNode::String(url));
                self.set("media-title", MpvNode::String(title));
                self.set("duration", MpvNode::Double(60.0));
                self.set("time-pos", MpvNode::Double(0.0));
                self.set("dwidth", MpvNode::Int64(640));
                self.set("dheight", MpvNode::Int64(360));
                self.set("idle-active", MpvNode::Flag(false));
                self.set("eof-reached", MpvNode::Flag(false));
                self.set("seekable", MpvNode::Flag(true));
                self.queue.push_back(Pending::Plain(ffi::MPV_EVENT_FILE_LOADED));
                self.queue.push_back(Pending::Plain(ffi::MPV_EVENT_VIDEO_RECONFIG));
                self.frame_due();
                (0, MpvNode::None)
            }
            "seek" => {
                let Ok(t) = arg(1).parse::<f64>() else { return (ffi::MPV_ERROR_INVALID_PARAMETER, MpvNode::None) };
                let now = self.props.get("time-pos").and_then(MpvNode::as_double).unwrap_or(0.0);
                let d = self.props.get("duration").and_then(MpvNode::as_double).unwrap_or(0.0);
                let to = match arg(2) {
                    m if m.starts_with("relative") => now + t,
                    m if m.starts_with("absolute-percent") => d * t / 100.0,
                    _ => t,
                };
                self.set("time-pos", MpvNode::Double(to.clamp(0.0, d.max(0.0))));
                self.queue.push_back(Pending::Plain(ffi::MPV_EVENT_SEEK));
                self.queue.push_back(Pending::Plain(ffi::MPV_EVENT_PLAYBACK_RESTART));
                self.frame_due();
                (0, MpvNode::None)
            }
            "cycle" if arg(1) == "pause" => {
                let paused = self.props.get("pause").and_then(MpvNode::as_flag).unwrap_or(false);
                self.set("pause", MpvNode::Flag(!paused));
                (0, MpvNode::None)
            }
            "stop" => {
                self.set("path", MpvNode::None);
                self.set("dwidth", MpvNode::Int64(0));
                self.set("dheight", MpvNode::Int64(0));
                self.set("idle-active", MpvNode::Flag(true));
                self.queue.push_back(Pending::EndFile { reason: ffi::MPV_END_FILE_REASON_STOP, error: 0 });
                self.queue.push_back(Pending::Plain(ffi::MPV_EVENT_IDLE));
                (0, MpvNode::None)
            }
            "quit" => {
                self.queue.push_back(Pending::Shutdown);
                (0, MpvNode::None)
            }
            "expand-path" => (0, MpvNode::String(format!("/home/test/{}", arg(1).trim_start_matches("~~/")))),
            "script-message" => {
                self.queue.push_back(Pending::Plain(ffi::MPV_EVENT_CLIENT_MESSAGE));
                (0, MpvNode::None)
            }
            _ => (ffi::MPV_ERROR_COMMAND, MpvNode::None),
        }
    }

    fn wake(&self) {
        if let Some((f, data)) = self.wakeup {
            // SAFETY: the callback and data the crate set.
            unsafe { f(data as *mut c_void) };
        }
    }
}

/// The args of a command node (an array of strings and numbers).
fn args_of(node: &MpvNode) -> Vec<String> {
    match node {
        MpvNode::Array(items) => items.iter().map(MpvNode::to_mpv_string).collect(),
        other => vec![other.to_mpv_string()],
    }
}

/// Values of a property's text as the fake keeps them (mpv's options parse it to their type).
fn parsed(name: &str, value: &str) -> MpvNode {
    match value {
        "yes" => MpvNode::Flag(true),
        "no" if name != "vid" => MpvNode::Flag(false),
        v => v.parse::<f64>().map(MpvNode::Double).unwrap_or_else(|_| MpvNode::String(v.to_string())),
    }
}

unsafe extern "C" fn client_api_version() -> c_ulong {
    (2 << 16) | 6
}
unsafe extern "C" fn error_string(code: c_int) -> *const c_char {
    match code {
        ffi::MPV_ERROR_SUCCESS => c"success".as_ptr(),
        ffi::MPV_ERROR_COMMAND => c"error running command".as_ptr(),
        ffi::MPV_ERROR_PROPERTY_UNAVAILABLE => c"property unavailable".as_ptr(),
        ffi::MPV_ERROR_LOADING_FAILED => c"loading failed".as_ptr(),
        ffi::MPV_ERROR_UNSUPPORTED => c"operation not supported".as_ptr(),
        _ => c"unknown error".as_ptr(),
    }
}
unsafe extern "C" fn free(p: *mut c_void) {
    if !p.is_null() {
        // SAFETY: strings the fake gave with CString::into_raw.
        drop(unsafe { CString::from_raw(p.cast()) });
    }
}
unsafe extern "C" fn create() -> *mut mpv_handle {
    Box::into_raw(Box::new(Handle(Mutex::new(Fake::default())))).cast()
}
unsafe extern "C" fn initialize(h: *mut mpv_handle) -> c_int {
    fake(h).initialized = true;
    0
}
unsafe extern "C" fn terminate_destroy(h: *mut mpv_handle) {
    // SAFETY: the handle `create` made, destroyed once.
    drop(unsafe { Box::from_raw(h as *mut Handle) });
}
unsafe extern "C" fn set_option_string(h: *mut mpv_handle, n: *const c_char, v: *const c_char) -> c_int {
    // SAFETY: NUL-terminated strings of the crate's.
    let (n, v) = unsafe { (string_of(n), string_of(v)) };
    let mut f = fake(h);
    f.options.push((n.clone(), v.clone()));
    let value = parsed(&n, &v);
    f.props.insert(n, value);
    0
}
unsafe extern "C" fn set_property(h: *mut mpv_handle, n: *const c_char, format: c_int, data: *mut c_void) -> c_int {
    if format != ffi::MPV_FORMAT_NODE {
        return ffi::MPV_ERROR_PROPERTY_FORMAT;
    }
    // SAFETY: a NUL-terminated name and a node tree of the crate's.
    let (n, v) = unsafe { (string_of(n), node_of(&*(data as *const mpv_node))) };
    let mut f = fake(h);
    f.set(&n, v);
    f.wake();
    0
}
unsafe extern "C" fn set_property_async(
    h: *mut mpv_handle,
    reply: u64,
    n: *const c_char,
    format: c_int,
    data: *mut c_void,
) -> c_int {
    // SAFETY: as set_property's.
    let code = unsafe { set_property(h, n, format, data) };
    let mut f = fake(h);
    f.queue.push_back(Pending::SetPropertyReply { reply, error: code });
    f.wake();
    0
}
unsafe extern "C" fn set_property_string(h: *mut mpv_handle, n: *const c_char, v: *const c_char) -> c_int {
    // SAFETY: NUL-terminated strings of the crate's.
    let (n, v) = unsafe { (string_of(n), string_of(v)) };
    let mut f = fake(h);
    let value = parsed(&n, &v);
    f.set(&n, value);
    f.wake();
    0
}
unsafe extern "C" fn get_property(h: *mut mpv_handle, n: *const c_char, format: c_int, data: *mut c_void) -> c_int {
    // SAFETY: a NUL-terminated name.
    let n = unsafe { string_of(n) };
    let mut f = fake(h);
    let Some(value) = f.props.get(&n).cloned().filter(|v| !v.is_none()) else {
        return ffi::MPV_ERROR_PROPERTY_UNAVAILABLE;
    };
    match format {
        ffi::MPV_FORMAT_NODE => {
            let Ok(c) = CNode::new(&value) else { return ffi::MPV_ERROR_GENERIC };
            // SAFETY: the crate's node to fill; the tree kept by the fake until it is destroyed.
            unsafe { *(data as *mut mpv_node) = c.root };
            f.given.push(c);
        }
        ffi::MPV_FORMAT_STRING => {
            let s = CString::new(value.to_mpv_string()).unwrap_or_default();
            // SAFETY: the crate's `char *` to fill (freed with `free`).
            unsafe { *(data as *mut *mut c_char) = s.into_raw() };
        }
        _ => return ffi::MPV_ERROR_PROPERTY_FORMAT,
    }
    0
}
unsafe extern "C" fn free_node_contents(_node: *mut mpv_node) {}
unsafe extern "C" fn command(h: *mut mpv_handle, args: *mut *const c_char) -> c_int {
    let mut list = Vec::new();
    // SAFETY: a NULL-terminated array of NUL-terminated strings of the crate's.
    unsafe {
        let mut p = args;
        while !(*p).is_null() {
            list.push(CStr::from_ptr(*p).to_string_lossy().into_owned());
            p = p.add(1);
        }
    }
    let mut f = fake(h);
    let (code, _) = f.run(&list);
    f.wake();
    code
}
unsafe extern "C" fn command_node(h: *mut mpv_handle, args: *mut mpv_node, result: *mut mpv_node) -> c_int {
    // SAFETY: a node tree of the crate's.
    let args = args_of(&unsafe { node_of(&*args) });
    let mut f = fake(h);
    let (code, value) = f.run(&args);
    if let Ok(c) = CNode::new(&value) {
        // SAFETY: the crate's node to fill.
        unsafe { *result = c.root };
        f.given.push(c);
    }
    f.wake();
    code
}
unsafe extern "C" fn command_node_async(h: *mut mpv_handle, reply: u64, args: *mut mpv_node) -> c_int {
    // SAFETY: a node tree of the crate's.
    let args = args_of(&unsafe { node_of(&*args) });
    let mut f = fake(h);
    let (error, result) = f.run(&args);
    f.queue.push_back(Pending::CommandReply { reply, error, result });
    f.wake();
    0
}
unsafe extern "C" fn observe_property(h: *mut mpv_handle, id: u64, n: *const c_char, _format: c_int) -> c_int {
    // SAFETY: a NUL-terminated name.
    let n = unsafe { string_of(n) };
    let mut f = fake(h);
    f.observed.push((id, n.clone()));
    // (mpv tells an observed property's value at once)
    let value = f.props.get(&n).cloned().unwrap_or_default();
    f.queue.push_back(Pending::Property { reply: id, name: n, value });
    f.wake();
    0
}
unsafe extern "C" fn unobserve_property(h: *mut mpv_handle, id: u64) -> c_int {
    fake(h).observed.retain(|(i, _)| *i != id);
    0
}
unsafe extern "C" fn request_log_messages(_h: *mut mpv_handle, _level: *const c_char) -> c_int {
    0
}
unsafe extern "C" fn hook_add(_h: *mut mpv_handle, _reply: u64, _name: *const c_char, _priority: c_int) -> c_int {
    0
}
unsafe extern "C" fn hook_continue(_h: *mut mpv_handle, _id: u64) -> c_int {
    0
}

unsafe extern "C" fn wait_event(h: *mut mpv_handle, _timeout: c_double) -> *mut mpv_event {
    let mut f = fake(h);
    let Some(next) = f.queue.pop_front() else {
        let mut none = Box::new(mpv_event {
            event_id: ffi::MPV_EVENT_NONE,
            error: 0,
            reply_userdata: 0,
            data: std::ptr::null_mut(),
        });
        let p: *mut mpv_event = &mut *none;
        f.held = Held { event: Some(none), ..Held::default() };
        return p;
    };
    let mut held = Held::default();
    let mut event = Box::new(mpv_event { event_id: 0, error: 0, reply_userdata: 0, data: std::ptr::null_mut() });
    match next {
        Pending::Plain(id) => event.event_id = id,
        Pending::Shutdown => event.event_id = ffi::MPV_EVENT_SHUTDOWN,
        Pending::SetPropertyReply { reply, error } => {
            event.event_id = ffi::MPV_EVENT_SET_PROPERTY_REPLY;
            event.reply_userdata = reply;
            event.error = error;
        }
        Pending::StartFile => {
            event.event_id = ffi::MPV_EVENT_START_FILE;
            let mut s = Box::new(ffi::mpv_event_start_file { playlist_entry_id: 1 });
            event.data = (&mut *s as *mut ffi::mpv_event_start_file).cast();
            held.start = Some(s);
        }
        Pending::EndFile { reason, error } => {
            event.event_id = ffi::MPV_EVENT_END_FILE;
            let mut s = Box::new(ffi::mpv_event_end_file {
                reason,
                error,
                playlist_entry_id: 1,
                playlist_insert_id: 0,
                playlist_insert_num_entries: 0,
            });
            event.data = (&mut *s as *mut ffi::mpv_event_end_file).cast();
            held.end = Some(s);
        }
        Pending::Property { reply, name, value } => {
            event.event_id = ffi::MPV_EVENT_PROPERTY_CHANGE;
            event.reply_userdata = reply;
            let name = CString::new(name).unwrap_or_default();
            let mut node = Box::new(CNode::new(&value).unwrap_or_else(|_| CNode::new(&MpvNode::None).unwrap()));
            let format = if value.is_none() { ffi::MPV_FORMAT_NONE } else { ffi::MPV_FORMAT_NODE };
            let mut p = Box::new(ffi::mpv_event_property {
                name: name.as_ptr(),
                format,
                data: (&mut node.root as *mut mpv_node).cast(),
            });
            event.data = (&mut *p as *mut ffi::mpv_event_property).cast();
            held.name = Some(name);
            held.node = Some(node);
            held.property = Some(p);
        }
        Pending::CommandReply { reply, error, result } => {
            event.event_id = ffi::MPV_EVENT_COMMAND_REPLY;
            event.reply_userdata = reply;
            event.error = error;
            let node = Box::new(CNode::new(&result).unwrap_or_else(|_| CNode::new(&MpvNode::None).unwrap()));
            let mut c = Box::new(ffi::mpv_event_command { result: node.root });
            event.data = (&mut *c as *mut ffi::mpv_event_command).cast();
            held.node = Some(node);
            held.command = Some(c);
        }
    }
    let p: *mut mpv_event = &mut *event;
    held.event = Some(event);
    f.held = held;
    p
}
unsafe extern "C" fn wakeup(h: *mut mpv_handle) {
    fake(h).wake();
}
unsafe extern "C" fn set_wakeup_callback(h: *mut mpv_handle, cb: ffi::WakeupCallback, data: *mut c_void) {
    fake(h).wakeup = cb.map(|cb| (cb, data as usize));
}

/// A render context: its instance's handle (the fake's `Render` lives in the instance).
struct Context(*mut mpv_handle);

unsafe extern "C" fn render_context_create(
    ctx: *mut *mut mpv_render_context,
    h: *mut mpv_handle,
    params: *mut mpv_render_param,
) -> c_int {
    let mut api_type = String::new();
    // SAFETY: an END-terminated parameter list of the crate's.
    unsafe {
        let mut p = params;
        while (*p).type_ != ffi::MPV_RENDER_PARAM_INVALID {
            if (*p).type_ == ffi::MPV_RENDER_PARAM_API_TYPE {
                api_type = string_of((*p).data as *const c_char);
            }
            p = p.add(1);
        }
    }
    if api_type != "sw" {
        return ffi::MPV_ERROR_NOT_IMPLEMENTED;
    }
    let mut f = fake(h);
    f.render = Some(Box::new(Render { api_type, update: None, frame_due: true, renders: 0, swaps: 0 }));
    // SAFETY: the crate's pointer to fill.
    unsafe { *ctx = Box::into_raw(Box::new(Context(h))).cast() };
    0
}
fn render_of(ctx: *mut mpv_render_context) -> *mut mpv_handle {
    // SAFETY: a context `render_context_create` made.
    unsafe { (*(ctx as *const Context)).0 }
}
unsafe extern "C" fn render_context_set_update_callback(
    ctx: *mut mpv_render_context,
    cb: ffi::WakeupCallback,
    data: *mut c_void,
) {
    if let Some(r) = fake(render_of(ctx)).render.as_mut() {
        r.update = cb.map(|cb| (cb, data as usize));
    }
}
unsafe extern "C" fn render_context_update(ctx: *mut mpv_render_context) -> u64 {
    let mut f = fake(render_of(ctx));
    let Some(r) = f.render.as_mut() else { return 0 };
    if std::mem::take(&mut r.frame_due) { ffi::MPV_RENDER_UPDATE_FRAME } else { 0 }
}
unsafe extern "C" fn render_context_render(ctx: *mut mpv_render_context, params: *mut mpv_render_param) -> c_int {
    let color = {
        let mut f = fake(render_of(ctx));
        let color = f.props.get("fake-color").and_then(MpvNode::as_int64).unwrap_or(0x10_20_30) as u32;
        if let Some(r) = f.render.as_mut() {
            r.renders += 1;
        }
        color
    };
    let (mut size, mut stride, mut pixels) = ([0i32; 2], 0usize, std::ptr::null_mut::<u8>());
    // SAFETY: an END-terminated parameter list of the crate's software renderer, as render.h says.
    unsafe {
        let mut p = params;
        while (*p).type_ != ffi::MPV_RENDER_PARAM_INVALID {
            match (*p).type_ {
                ffi::MPV_RENDER_PARAM_SW_SIZE => size = *((*p).data as *const [i32; 2]),
                ffi::MPV_RENDER_PARAM_SW_STRIDE => stride = *((*p).data as *const usize),
                ffi::MPV_RENDER_PARAM_SW_POINTER => pixels = (*p).data.cast(),
                _ => {}
            }
            p = p.add(1);
        }
        if pixels.is_null() || size[0] <= 0 || size[1] <= 0 || stride < size[0] as usize * 4 {
            return ffi::MPV_ERROR_INVALID_PARAMETER;
        }
        for y in 0..size[1] as usize {
            let row = std::slice::from_raw_parts_mut(pixels.add(y * stride), size[0] as usize * 4);
            for px in row.as_chunks_mut::<4>().0 {
                *px = [(color >> 16) as u8, (color >> 8) as u8, color as u8, 0];
            }
        }
    }
    0
}
unsafe extern "C" fn render_context_report_swap(ctx: *mut mpv_render_context) {
    if let Some(r) = fake(render_of(ctx)).render.as_mut() {
        r.swaps += 1;
    }
}
unsafe extern "C" fn render_context_free(ctx: *mut mpv_render_context) {
    let h = render_of(ctx);
    fake(h).render = None;
    // SAFETY: the context made by `render_context_create`, freed once.
    drop(unsafe { Box::from_raw(ctx as *mut Context) });
}

/// Asks the fake's render context for a frame (as mpv's video thread does when one is due): its update callback.
pub(crate) fn frame_due(handle: *mut mpv_handle) {
    let update = {
        let mut f = fake(handle);
        let Some(r) = f.render.as_mut() else { return };
        r.frame_due = true;
        r.update
    };
    if let Some((cb, data)) = update {
        // SAFETY: the callback and data the crate set.
        unsafe { cb(data as *mut c_void) };
    }
}

/// The fake's function table.
pub(crate) static API: Api = Api {
    client_api_version,
    error_string,
    free,
    create,
    initialize,
    terminate_destroy,
    set_option_string,
    set_property,
    set_property_string,
    set_property_async,
    get_property,
    free_node_contents,
    command,
    command_node,
    command_node_async,
    observe_property,
    unobserve_property,
    request_log_messages,
    hook_add,
    hook_continue,
    wait_event,
    wakeup,
    set_wakeup_callback,
    render_context_create,
    render_context_set_update_callback,
    render_context_update,
    render_context_render,
    render_context_report_swap,
    render_context_free,
};
