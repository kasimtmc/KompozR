//! The media session on Android (kompoz-media-session's platform session; Nucleus's AndroidMediaSession): a framework
//! `MediaSession` through KompozMediaSession — a Kotlin class of `:kompoz-media` (beside the player's), with
//! KompozPlaybackService's media notification and background playback. The session's calls are made on the UI thread
//! (Java's main thread); its callbacks come back as `nativeCommand` with the session's id, on the main looper too,
//! and reach the binding through a queue its dispatcher reads (so they run in the loop's turn, as every event).
//!
//! Without `:kompoz-media` in the app the platform's session is the desktop's (kompoz-media-control's), which has no
//! backend here: nothing is shown, as Nucleus without its service.
//!
//! An FFI module: what Java passes is raw; each `unsafe` block says why it holds.

#![allow(unsafe_code)]

use super::app::VM;
use super::jni::{Env, Global, JNIEnv, JObject, Local, MethodId, jint, jlong, jvalue, native};
use super::log_line;
use super::natives::guard;
use kompoz_coroutines::Dispatcher;
use kompoz_media_control::{UiQueue, UiSender};
use kompoz_media_session::{PlatformMediaSession, SessionCommand, SessionState, set_platform_media_session_factory};
use std::cell::RefCell;
use std::collections::HashMap;
use std::ffi::{CStr, c_void};
use std::rc::Rc;
use std::sync::atomic::{AtomicI64, Ordering};
use std::sync::{Mutex, OnceLock};

/// KompozMediaSession's class and its methods.
struct Java {
    class: Global,
    attach: MethodId,
    create: MethodId,
    show: MethodId,
    release: MethodId,
    control: MethodId,
}

// SAFETY: a global reference is valid on every thread, this one the process's for good; the method ids are plain
// identifiers. Only the UI thread calls them.
unsafe impl Send for Java {}
// SAFETY: as above.
unsafe impl Sync for Java {}

static JAVA: OnceLock<Java> = OnceLock::new();

/// The sessions listening, by id: where their callbacks go.
static SENDERS: Mutex<Option<HashMap<jlong, UiSender<SessionCommand>>>> = Mutex::new(None);
static NEXT: AtomicI64 = AtomicI64::new(1);

fn senders<R>(f: impl FnOnce(&mut HashMap<jlong, UiSender<SessionCommand>>) -> R) -> R {
    let mut s = SENDERS.lock().unwrap_or_else(|e| e.into_inner());
    f(s.get_or_insert_with(HashMap::new))
}

/// KompozMediaSession found and its native registered (JNI_OnLoad, where the app's classes are), the platform's
/// session set; without it (no `:kompoz-media` in the app) nothing.
pub(super) fn load(env: &Env<'_>) {
    let found = (|| {
        let class = env.find_class(c"dev/kompozr/media/KompozMediaSession")?;
        let m = |name: &CStr, signature: &CStr| env.method(&class, name, signature);
        let s = |name: &CStr, signature: &CStr| env.static_method(&class, name, signature);
        let java = Java {
            attach: s(c"attach", c"(Landroid/content/Context;)V")?,
            create: s(c"create", c"(J)Ldev/kompozr/media/KompozMediaSession;")?,
            show: m(c"show", c"([B[B[BZJJZZ)V")?,
            release: m(c"release", c"()V")?,
            control: m(c"control", c"(IJ)[B")?,
            class: env.new_global(class.object())?,
        };
        let natives = [native(c"nativeCommand", c"(JIJ)V", native_command as *mut c_void)];
        env.register_natives(&class, &natives).then_some(java)
    })();
    let Some(java) = found else {
        log_line("kompoz: no KompozMediaSession (no :kompoz-media in the app): the system's media controls are off");
        return;
    };
    let _ = JAVA.set(java);
    set_platform_media_session_factory(Some(Rc::new(|| {
        Rc::new(AndroidMediaSession { state: RefCell::new(None) }) as Rc<dyn PlatformMediaSession>
    })));
}

/// The sessions' context: the activity's application.
pub(super) fn attach(env: &Env<'_>, activity: JObject) {
    if let Some(java) = JAVA.get() {
        env.call_static_void(java.class.object(), java.attach, &[activity.into()]);
    }
}

fn java() -> Option<(Env<'static>, &'static Java)> {
    Some((VM.get()?.env()?, JAVA.get()?))
}

/// A started session: its id, its Java object, the queue its callbacks come through.
struct Started {
    id: jlong,
    object: Global,
    _queue: UiQueue<SessionCommand>,
}

/// One binding's session (Nucleus's AndroidMediaSession): made as it starts, released with it.
struct AndroidMediaSession {
    state: RefCell<Option<Started>>,
}

impl PlatformMediaSession for AndroidMediaSession {
    fn update(&self, state: &SessionState) {
        let started = self.state.borrow();
        let (Some(s), Some((env, java))) = (started.as_ref(), java()) else { return };
        let text = |t: &Option<String>| t.as_deref().and_then(|t| env.new_bytes(t.as_bytes()));
        let (title, artist, artwork) = (text(&state.title), text(&state.artist), text(&state.artwork_uri));
        let object = |l: &Option<Local<'_>>| -> jvalue { l.as_ref().map_or(JObject::null(), |l| l.object()).into() };
        let args = [
            object(&title),
            object(&artist),
            object(&artwork),
            state.playing.into(),
            jvalue::from(state.position_ms),
            jvalue::from(state.duration_ms),
            state.has_next.into(),
            state.has_previous.into(),
        ];
        env.call_void(s.object.object(), java.show, &args);
    }

    fn start(&self, on_command: Rc<dyn Fn(SessionCommand)>) {
        let Some((env, java)) = java() else { return };
        let id = NEXT.fetch_add(1, Ordering::Relaxed);
        let queue = UiQueue::start(Dispatcher::try_main().as_ref(), move |command| on_command(command));
        let made = env.call_static_object(java.class.object(), java.create, &[jvalue::from(id)]);
        let Some(object) = made.and_then(|m| env.new_global(m.object())) else {
            log_line("kompoz: the media session couldn't be made (no application context)");
            return;
        };
        senders(|s| s.insert(id, queue.sender()));
        CURRENT.with(|c| *c.borrow_mut() = env.new_global(object.object()));
        *self.state.borrow_mut() = Some(Started { id, object, _queue: queue });
    }

    fn release(&self) {
        let Some(started) = self.state.borrow_mut().take() else { return };
        senders(|s| s.remove(&started.id));
        if let Some((env, java)) = java() {
            env.call_void(started.object.object(), java.release, &[]);
        }
        CURRENT.with(|c| *c.borrow_mut() = None);
    }
}

thread_local! {
    /// The session started last (what [`control`] acts on).
    static CURRENT: RefCell<Option<Global>> = const { RefCell::new(None) };
}

/// The command a callback's code is (KompozMediaSession's constants).
fn command_of(code: jint, value: jlong) -> Option<SessionCommand> {
    Some(match code {
        0 => SessionCommand::Play,
        1 => SessionCommand::Pause,
        2 => SessionCommand::Stop,
        3 => SessionCommand::Next,
        4 => SessionCommand::Previous,
        5 => SessionCommand::SeekTo { position_ms: value },
        6 => SessionCommand::SeekBy { offset_ms: value },
        _ => return None,
    })
}

extern "system" fn native_command(_: *mut JNIEnv, _: JObject, id: jlong, code: jint, value: jlong) {
    guard("KompozMediaSession.nativeCommand", (), || {
        let Some(command) = command_of(code, value) else { return };
        if let Some(sender) = senders(|s| s.get(&id).cloned()) {
            sender.send(command);
        }
    });
}

/// What the system's controls do, done to the session started last through its controller — the system's media
/// session service and back (for a check: the showcase's): `command` one of [`SessionCommand`]'s (Toggle as Play;
/// none: nothing), then what the system's side sees ("title\tartist\tstate\tposition\tduration\tactions",
/// PlaybackState's state and actions). None without a session.
pub fn control(command: Option<SessionCommand>) -> Option<String> {
    let (code, value): (jint, jlong) = match command {
        None => (-1, 0),
        Some(SessionCommand::Play | SessionCommand::Toggle) => (0, 0),
        Some(SessionCommand::Pause) => (1, 0),
        Some(SessionCommand::Stop) => (2, 0),
        Some(SessionCommand::Next) => (3, 0),
        Some(SessionCommand::Previous) => (4, 0),
        Some(SessionCommand::SeekTo { position_ms }) => (5, position_ms),
        Some(SessionCommand::SeekBy { offset_ms }) => (6, offset_ms),
    };
    let (env, java) = java()?;
    CURRENT.with(|c| {
        let current = c.borrow();
        let object = current.as_ref()?;
        let text = env.call_object(object.object(), java.control, &[code.into(), value.into()])?;
        env.utf8(text.object())
    })
}
