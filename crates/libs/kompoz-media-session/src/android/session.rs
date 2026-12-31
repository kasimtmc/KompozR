//! The media session and the media library on Android (kompoz-media-session's platform session and library;
//! Nucleus's AndroidMediaSession), whichever engine plays: with the `media3` feature, Media3's `MediaLibrarySession`
//! of `:kompoz-media-session-media3` (kompoz-media-session-media3's Gradle module) — KompozMediaSession showing a
//! binding's playback in it, KompozMediaLibrary its browsable tree (sent as android/library.rs's JSON),
//! KompozPlaybackService publishing it (Media3's media notification, background playback, Android Auto's and the
//! system's other browsers); (stage 21) else the framework's own `android.media.session.MediaSession` of
//! `:kompoz-media-session` (this library's own Gradle module, no AndroidX) — KompozPlatformMediaSession with the same
//! methods, KompozMediaPlaybackService's MediaStyle notification and background playback, no browsable library (the
//! library's platform side is none: [`crate::media_library_available`] false). The calls are
//! made on the UI thread (Java's main thread); the callbacks come back as `nativeCommand` with the session's id and
//! `nativePlay` with the items' numbers, on the main looper too, and reach the binding through a queue its dispatcher
//! reads (so they run in the loop's turn, as every event).
//!
//! Without either module in the app the platform's session is the desktop's (kompoz-media-control's), which has no
//! backend here, and the library is none: nothing is shown, as Nucleus without its service.
//!
//! An FFI module: what Java passes is raw; each `unsafe` block says why it holds.

#![allow(unsafe_code)]

use super::VM;
use super::guard;
use super::jni::{Env, Global, JNIEnv, JObject, Local, MethodId, jint, jlong, jvalue, native};
use super::library;
use super::log_line;
use crate::{
    LibraryItem, LibraryPlayRequest, PlatformMediaLibrary, PlatformMediaSession, SessionCommand, SessionState,
    set_platform_media_library_factory, set_platform_media_session_factory,
};
use kompoz_coroutines::Dispatcher;
use kompoz_media_control::{UiQueue, UiSender};
use std::cell::RefCell;
use std::collections::HashMap;
use std::ffi::{CStr, c_void};
use std::rc::Rc;
use std::sync::atomic::{AtomicI64, Ordering};
use std::sync::{Mutex, OnceLock};

/// The session's class and its methods (Media3's KompozMediaSession's, or the framework's KompozPlatformMediaSession:
/// the same), KompozMediaLibrary's and its check's (Media3's only).
struct Java {
    class: Global,
    attach: MethodId,
    create: MethodId,
    show: MethodId,
    release: MethodId,
    control: MethodId,
    library: Option<LibraryJava>,
}

/// KompozMediaLibrary and its check (`:kompoz-media-session-media3`'s).
struct LibraryJava {
    library: Global,
    set_library: MethodId,
    clear_library: MethodId,
    check: Global,
    check_start: MethodId,
    check_result: MethodId,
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

/// The session's class found and its natives registered (JNI_OnLoad, where the app's classes are), the platform's
/// session set: Media3's (`:kompoz-media-session-media3`, the `media3` feature) with its library, else (stage 21) the
/// framework's (`:kompoz-media-session`) without one; without either module in the app nothing.
pub(crate) fn load(env: &Env<'_>) {
    super::artwork::load(env);
    let session = |name: &CStr, created: &CStr| -> Option<(Local<'_>, Java)> {
        let class = env.find_class(name)?;
        let m = |name: &CStr, signature: &CStr| env.method(&class, name, signature);
        let s = |name: &CStr, signature: &CStr| env.static_method(&class, name, signature);
        let java = Java {
            attach: s(c"attach", c"(Landroid/content/Context;)V")?,
            create: s(c"create", created)?,
            show: m(c"show", c"([B[B[BZJJZZ)V")?,
            release: m(c"release", c"()V")?,
            control: m(c"control", c"(IJ)[B")?,
            class: env.new_global(class.object())?,
            library: None,
        };
        let natives = [native(c"nativeCommand", c"(JIJ)V", native_command as *mut c_void)];
        env.register_natives(&class, &natives).then_some((class, java))
    };
    let media3 = (|| {
        let (_, mut java) = session(
            c"dev/kompozr/media/session/media3/KompozMediaSession",
            c"(J)Ldev/kompozr/media/session/media3/KompozMediaSession;",
        )?;
        let library = env.find_class(c"dev/kompozr/media/session/media3/KompozMediaLibrary")?;
        let check = env.find_class(c"dev/kompozr/media/session/media3/KompozMediaLibraryCheck")?;
        java.library = Some(LibraryJava {
            set_library: env.static_method(&library, c"setLibrary", c"([B)V")?,
            clear_library: env.static_method(&library, c"clearLibrary", c"()V")?,
            library: env.new_global(library.object())?,
            check_start: env.static_method(&check, c"start", c"(Z[B[B)V")?,
            check_result: env.static_method(&check, c"result", c"()[B")?,
            check: env.new_global(check.object())?,
        });
        let library_natives = [native(c"nativePlay", c"([II)V", native_play as *mut c_void)];
        env.register_natives(&library, &library_natives).then_some(java)
    })();
    let found = media3.or_else(|| {
        let (class, java) = session(
            c"dev/kompozr/media/session/KompozPlatformMediaSession",
            c"(J)Ldev/kompozr/media/session/KompozPlatformMediaSession;",
        )?;
        // (its artwork's downloads, as Media3's provider's: the core HTTP layer)
        super::artwork::register(env, &class);
        Some(java)
    });
    let Some(java) = found else {
        log_line(
            "kompoz: no KompozR media session (no :kompoz-media-session in the app): the system's media controls are off",
        );
        return;
    };
    let library = java.library.is_some();
    let _ = JAVA.set(java);
    set_platform_media_session_factory(Some(Rc::new(|| {
        Rc::new(AndroidMediaSession { state: RefCell::new(None) }) as Rc<dyn PlatformMediaSession>
    })));
    if library {
        set_platform_media_library_factory(Some(Rc::new(|| {
            Rc::new(AndroidMediaLibrary { queue: RefCell::new(None) }) as Rc<dyn PlatformMediaLibrary>
        })));
    }
}

/// The sessions' context: the activity's application.
pub(crate) fn attach(env: &Env<'_>, activity: JObject) {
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
        let Some((env, java)) = java() else { return };
        env.call_void(started.object.object(), java.release, &[]);
        // (only if it is this one: a binding started before the one before it was released — picture-in-picture's
        // player taking over the page's — is the current one)
        CURRENT.with(|c| {
            let mut c = c.borrow_mut();
            if c.as_ref().is_some_and(|g| env.same(g.object(), started.object.object())) {
                *c = None;
            }
        });
    }
}

kompoz_runtime::tls::thread_local! {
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

kompoz_runtime::tls::thread_local! {
    /// The tree shown last (the UI thread's: Java's main thread, where `nativePlay` comes): what the numbers a
    /// browser's request comes back as mean.
    static LIBRARY: RefCell<Option<LibraryItem>> = const { RefCell::new(None) };
    /// Where those requests go: the library started last.
    static PLAYS: RefCell<Option<UiSender<LibraryPlayRequest>>> = const { RefCell::new(None) };
}

/// The app's library (one per app: the latest binding's), shown by KompozMediaLibrary.
struct AndroidMediaLibrary {
    queue: RefCell<Option<UiQueue<LibraryPlayRequest>>>,
}

impl PlatformMediaLibrary for AndroidMediaLibrary {
    fn show(&self, root: &LibraryItem) {
        let Some((env, java)) = java() else { return };
        let Some(l) = &java.library else { return };
        let Some(json) = env.new_bytes(library::to_json(root).as_bytes()) else { return };
        LIBRARY.with(|l| *l.borrow_mut() = Some(root.clone()));
        env.call_static_void(l.library.object(), l.set_library, &[json.object().into()]);
    }

    fn start(&self, on_play: Rc<dyn Fn(LibraryPlayRequest)>) {
        let queue = UiQueue::start(Dispatcher::try_main().as_ref(), move |request| on_play(request));
        PLAYS.with(|p| *p.borrow_mut() = Some(queue.sender()));
        *self.queue.borrow_mut() = Some(queue);
    }

    fn release(&self) {
        if self.queue.borrow_mut().take().is_none() {
            return;
        }
        PLAYS.with(|p| *p.borrow_mut() = None);
        LIBRARY.with(|l| *l.borrow_mut() = None);
        if let Some((env, java)) = java()
            && let Some(l) = &java.library
        {
            env.call_static_void(l.library.object(), l.clear_library, &[]);
        }
    }
}

extern "system" fn native_play(_: *mut JNIEnv, _: JObject, numbers: JObject, start: jint) {
    guard("KompozMediaLibrary.nativePlay", (), || {
        let Some((env, _)) = java() else { return };
        let numbers = env.ints(numbers);
        let request = LIBRARY.with(|l| l.borrow().as_ref().and_then(|root| library::resolve(root, &numbers, start)));
        if let (Some(request), Some(sender)) = (request, PLAYS.with(|p| p.borrow().clone())) {
            sender.send(request);
        }
    });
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

/// The library browsed and played as Android Auto does (for a check: the showcase's), through a browser bound to the
/// app's playback service: KompozMediaLibraryCheck's walk of the tree, a search for `search`, the artwork read back,
/// a Media3 browser's root, `play` played from the browser's session (`own`: by the service's own player, the app's
/// library taken back first). Its lines come from [`library_check_result`].
pub fn library_check(own: bool, play: &str, search: &str) -> bool {
    let Some((env, java)) = java() else { return false };
    let Some(java) = &java.library else { return false };
    let (Some(play), Some(search)) = (env.new_bytes(play.as_bytes()), env.new_bytes(search.as_bytes())) else {
        return false;
    };
    env.call_static_void(
        java.check.object(),
        java.check_start,
        &[own.into(), play.object().into(), search.object().into()],
    )
}

/// The lines of the check [`library_check`] started, once it is done (tab-separated fields: `root`, `item`, `art`,
/// `search`, `media3`, `playing`, `paused`, `stopped`, or `failed` and why).
pub fn library_check_result() -> Option<String> {
    let (env, java) = java()?;
    let java = java.library.as_ref()?;
    let lines = env.call_static_object(java.check.object(), java.check_result, &[])?;
    env.utf8(lines.object())
}
