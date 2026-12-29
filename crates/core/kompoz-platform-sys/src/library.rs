//! The KompozR libraries a program has, and their installers: what a library that carries its own platform backends
//! (a media engine, a WebView engine, a system service) is installed with as a platform starts, without the core
//! naming it.
//!
//! **Registering.** A library registers itself by being linked: [`library!`](crate::library!), written once at the
//! root of the library's crate, puts its [`Library`] — its name and its hooks — into a linked section of the program
//! ([`linked`](crate::linked)). The platforms call the hooks of every library of the program at fixed points.
//!
//! **Linked means used.** rustc links a crate only when the program uses it (any path into it, or a crate the
//! program uses does), and a linker pulls an object out of an rlib's archive only when something refers to it: a
//! library added to `Cargo.toml` and never named would be left out, and its installers with it (the problem every
//! linker-section registry has). So each library is *anchored* — referred to by name from code that is surely
//! linked:
//! - the umbrella `kompoz` anchors every library it re-exports (per enabled feature): an app on the umbrella writes
//!   nothing;
//! - an app on the crates directly writes [`link_libraries!`](crate::link_libraries!) once (in `main.rs`, or its
//!   Android library's `lib.rs`) naming the libraries it added: `kompoz_platform::link_libraries!(kompoz_mpv);` —
//!   each library's static is referred to from a `#[used]` static of the app's, which the linker keeps, so the
//!   library's object (and its section's entry) is pulled in whatever else of it the app uses, with LTO and
//!   `--gc-sections` too;
//! - or the explicit fallback, [`add`] (the app's `App::library(..)`), which needs no section at all (a static
//!   library handed to another linker, a target with none of the object formats, tests).
//!
//! **Hooks and when they run.** All on the UI thread (the app's main thread; on the web the page's, never a worker's:
//! the decoder worker's module runs no app and calls none). Every entry point may be reached more than once, or
//! several of them in one process: each hook runs as described, never twice for the same phase.
//!
//! | Hook | Runs | Called from |
//! |---|---|---|
//! | [`on_register`](Library::on_register) | once per process, first (no handles: what needs none); on a desktop before the app's single-instance claim (`App::single_instance`), the start hooks after it | [`register_libraries`]: `App::run`, Android's `JNI_OnLoad` and `KompozRuntime.ensureStarted`, and before any other hook |
//! | [`on_jni_load`](Library::on_jni_load) | once per process (Android): the library's natives registered | `JNI_OnLoad`, after the core's natives |
//! | [`on_start`](Library::on_start) | per platform start, once until it stops (the display connected, the JNI env and context, the loop's handles there) | see below |
//! | [`on_stop`](Library::on_stop) | per platform stop, reverse order, only for those started | see below |
//! | [`on_info`](Library::on_info) | (stage 20) when `KOMPOZ_INFO=1`'s block is written, after the start hooks: a line of what it installed | the app core, after the first window's GPU started |
//!
//! | Platform | [`start_libraries`] | [`stop_libraries`] |
//! |---|---|---|
//! | Wayland, X11 | the display connected, the platform's own services installed, before the first window | the event loop ended |
//! | Windows, macOS | the same | the loop ended (where the WebView's engines are uninstalled) |
//! | Android | `KompozRuntime.ensureStarted` (an activity, the application, a service, a notification's button: the process's runtime, with the app's context), before the app's process hook | never (the process ends) |
//! | web | as the app's run starts, before the first frame (the page's main thread) | never (the page ends) |
//! | headless | `run_headless`, before the windows start | the windows ended |
//!
//! A platform that starts again in the same process (tests, a second app) after it stopped calls the start hooks
//! again: a start hook installs what is per UI thread (thread-local factories) each time.
//!
//! **Order.** Deterministic, whatever the linker's order: by [`rank`](Library::rank) (0 unless a library says,
//! lower first), then by name; stop hooks in the reverse order. A name is there once: a library both linked and
//! added explicitly is installed once.
//!
//! **Late.** A library [`add`]ed after its phases ran (Android's app is made after `JNI_OnLoad`) has its hooks run
//! as it is added, as they would have been: register, JNI (Android, with the calling thread's env), start.
//!
//! `KOMPOZ_LOG_LIBRARIES=1` logs the libraries as a platform starts them.

use std::ffi::c_void;
use std::sync::{Mutex, MutexGuard};

/// The platform a library's hooks are called on.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum PlatformKind {
    /// No display: the headless platform (tests, scripts, previews' pictures).
    Headless,
    /// Linux's Wayland platform.
    Wayland,
    /// Linux's X11 platform.
    X11,
    /// The Windows platform (Win32).
    Windows,
    /// The macOS platform (AppKit).
    MacOs,
    /// The Android platform (the app's library in its activity, or its process's runtime without one).
    Android,
    /// The web platform (the page's canvas).
    Web,
}

/// What a library's [`on_start`](Library::on_start) hook is told.
#[derive(Clone, Copy, Debug)]
#[non_exhaustive]
pub struct Start {
    /// The platform starting.
    pub platform: PlatformKind,
    /// Android: the starting thread's `JNIEnv *` and the app's `Context` (a local reference valid during the hook),
    /// as addresses.
    android: Option<(usize, usize)>,
}

impl Start {
    /// What a start on `platform` tells its hooks (Android's: [`Start::android`]).
    pub fn new(platform: PlatformKind) -> Start {
        Start { platform, android: None }
    }

    /// Android's start: the starting thread's `JNIEnv *` and the app's `Context` (a reference valid while the hooks
    /// run).
    pub fn android(env: *mut c_void, context: *mut c_void) -> Start {
        Start { platform: PlatformKind::Android, android: Some((env as usize, context as usize)) }
    }

    /// Android: the starting thread's `JNIEnv *` and the app's `android.content.Context` (a `jobject`, valid during
    /// the hook), as addresses; none elsewhere.
    pub fn android_handles(&self) -> Option<(*mut c_void, *mut c_void)> {
        self.android.map(|(env, context)| (env as *mut c_void, context as *mut c_void))
    }

    /// Android: the starting thread's env and the app's `android.content.Context` (a local reference, valid during the
    /// hook); none elsewhere.
    #[cfg(target_os = "android")]
    #[allow(unsafe_code)]
    pub fn android_context(&self) -> Option<(crate::android::jni::Env<'_>, crate::android::jni::JObject)> {
        use crate::android::jni::{Env, JNIEnv, JObject, jobject};
        let (env, context) = self.android?;
        // SAFETY: what `Start::android` was made with — the starting thread's env and a reference the runtime holds
        // while the hooks run (this borrow of `self` doesn't outlive them).
        Some(unsafe { (Env::from_raw(env as *mut JNIEnv), JObject::from_held(context as jobject)) })
    }
}

/// What a library's [`on_stop`](Library::on_stop) hook is told.
#[derive(Clone, Copy, Debug)]
#[non_exhaustive]
pub struct Stop {
    /// The platform stopping.
    pub platform: PlatformKind,
}

/// What a library's [`on_jni_load`](Library::on_jni_load) hook is given (Android's `JNI_OnLoad`): the loading
/// thread's env, whose class loader is the app's — where a library finds its Kotlin classes and registers its
/// natives (`RegisterNatives`).
#[derive(Debug)]
pub struct JniLoad {
    env: *mut c_void,
}

impl JniLoad {
    /// The `JNIEnv *` of the loading thread, as an address (`JNIEnv *` on Android; never made elsewhere).
    pub fn raw_env(&self) -> *mut c_void {
        self.env
    }

    /// The loading thread's env.
    #[cfg(target_os = "android")]
    #[allow(unsafe_code)]
    pub fn env(&self) -> crate::android::jni::Env<'_> {
        // SAFETY: the env `load_libraries_jni` was called with: the loading thread's, alive during the hook.
        unsafe { crate::android::jni::Env::from_raw(self.env.cast()) }
    }
}

/// A KompozR library as the platforms install it: its name and its hooks. Made in a `const` and registered with
/// [`library!`](crate::library!) (linked) or [`add`] (explicitly).
///
/// ```ignore
/// fn start(start: &kompoz_platform_sys::library::Start) {
///     my_library::set_engine_factory(engine_for(start.platform));
/// }
/// kompoz_platform_sys::library!(Library::new("my-library").on_start(start));
/// ```
#[derive(Clone, Copy, Debug)]
pub struct Library {
    name: &'static str,
    rank: i32,
    register: Option<fn()>,
    jni_load: Option<fn(&JniLoad)>,
    start: Option<fn(&Start)>,
    stop: Option<fn(&Stop)>,
    info: Option<fn() -> String>,
}

impl Library {
    /// A library named `name` (its crate's name, `kompoz-mpv`: what orders it and what the log says), no hooks yet.
    pub const fn new(name: &'static str) -> Library {
        Library { name, rank: 0, register: None, jni_load: None, start: None, stop: None, info: None }
    }

    /// Where it goes among the others: lower first, 0 unless said (equal ranks by name). For a library whose
    /// hooks need another's done first.
    pub const fn rank(mut self, rank: i32) -> Library {
        self.rank = rank;
        self
    }

    /// Called once per process, before any other hook (see the [module](self)'s table): what needs no handles.
    pub const fn on_register(mut self, hook: fn()) -> Library {
        self.register = Some(hook);
        self
    }

    /// Android: called once per process in `JNI_OnLoad`: where the library registers its natives.
    pub const fn on_jni_load(mut self, hook: fn(&JniLoad)) -> Library {
        self.jni_load = Some(hook);
        self
    }

    /// Called as a platform starts (see the [module](self)'s table), on the UI thread.
    pub const fn on_start(mut self, hook: fn(&Start)) -> Library {
        self.start = Some(hook);
        self
    }

    /// Called as a platform stops (see the [module](self)'s table), on the UI thread, in the reverse order.
    pub const fn on_stop(mut self, hook: fn(&Stop)) -> Library {
        self.stop = Some(hook);
        self
    }

    /// (stage 20) What it says of itself in `KOMPOZ_INFO=1`'s block, after it started (a media library: the engine it
    /// installed for the platform): a line's text, empty for nothing.
    pub const fn on_info(mut self, hook: fn() -> String) -> Library {
        self.info = Some(hook);
        self
    }

    /// Its line of `KOMPOZ_INFO`'s block ([`on_info`](Library::on_info)): none if it says nothing.
    pub fn info(&self) -> Option<String> {
        self.info.map(|hook| hook()).filter(|line| !line.is_empty())
    }

    /// Its name.
    pub const fn name(&self) -> &'static str {
        self.name
    }

    /// Its rank.
    pub const fn rank_of(&self) -> i32 {
        self.rank
    }
}

/// Registers a [`Library`] (a `const` expression) by linking: the library's hooks are called by every platform of a
/// program that links the crate this is written in. Once per crate, **at the crate's root**: it also defines the
/// crate's `KOMPOZ_LIBRARY` static, which [`link_libraries!`](crate::link_libraries!) anchors by name (and its
/// export on the web is named after the crate's package).
///
/// ```ignore
/// kompoz_platform_sys::library!(kompoz_platform_sys::library::Library::new("kompoz-mpv").on_start(start));
/// ```
#[macro_export]
macro_rules! library {
    ($library:expr $(,)?) => {
        /// This crate's KompozR library: what `link_libraries!` names to anchor it, what its linked slot refers to.
        #[doc(hidden)]
        pub static KOMPOZ_LIBRARY: $crate::library::Library = $library;

        $crate::linked_slot!(
            elf = "kompoz_libraries",
            macho = "__kompozlib",
            pe = ".kpzlib",
            export = ::core::concat!("kompoz_library$", ::core::env!("CARGO_PKG_NAME")),
            $crate::library::Library = &KOMPOZ_LIBRARY
        );
    };
}

/// Anchors KompozR libraries by their crates' names, so the program links them even where it uses nothing else of
/// them: written once by an app on the crates directly (`main.rs`; an Android app's library's `lib.rs`), by the
/// umbrella `kompoz` for the libraries it re-exports. Each crate named must have written [`library!`](crate::library!)
/// at its root. A `#[used]` static of the calling crate refers to each library's static, so the linker keeps that
/// library's object — and its linked slot — with LTO and `--gc-sections` too.
///
/// ```ignore
/// kompoz_platform::link_libraries!(kompoz_mpv, kompoz_media_control);
/// ```
#[macro_export]
macro_rules! link_libraries {
    ($($krate:ident),* $(,)?) => {
        const _: () = {
            #[used]
            static ANCHORS: &[&$crate::library::Library] = &[$(&$krate::KOMPOZ_LIBRARY),*];
        };
    };
}

crate::linked_section!(
    /// The libraries' section.
    mod section: Library;
    elf = "kompoz_libraries", macho = "__kompozlib", pe = ".kpzlib", wasm = "kompoz_library$"
);

/// The libraries linked into the program ([`library!`](crate::library!)), in the linker's order.
pub fn linked() -> Vec<Library> {
    section::entries().into_iter().copied().collect()
}

/// The linked section's layout, for a test's log: its bounds' addresses and how many slots are between them.
pub fn linked_layout() -> (usize, usize, usize) {
    section::layout()
}

/// What the registry keeps at run time.
struct State {
    /// The libraries added explicitly ([`add`]), in the order they were.
    added: Vec<Library>,
    /// The libraries whose register hook ran (or is running), by name; whether the register phase ran.
    registered: Vec<&'static str>,
    registering: bool,
    /// The libraries whose JNI hook ran, by name; whether `JNI_OnLoad` ran (and its env, for late ones: none here,
    /// the calling thread's is asked for).
    jni_loaded: Vec<&'static str>,
    jni_loading: bool,
    /// The platform started (none: none, or it stopped), and the libraries started on it, by name.
    started: Option<Start>,
    started_names: Vec<&'static str>,
}

static STATE: Mutex<State> = Mutex::new(State {
    added: Vec::new(),
    registered: Vec::new(),
    registering: false,
    jni_loaded: Vec::new(),
    jni_loading: false,
    started: None,
    started_names: Vec::new(),
});

fn state() -> MutexGuard<'static, State> {
    STATE.lock().unwrap_or_else(|e| e.into_inner())
}

/// (stage 20) The platform the libraries were started on, none before (or after it stopped).
pub fn started_platform() -> Option<PlatformKind> {
    state().started.map(|s| s.platform)
}

/// The libraries of the program in the order their hooks run: the linked ones and the added ones, each name once
/// (the first registration of a name kept: linked before added), sorted by rank, then by name.
pub fn libraries() -> Vec<Library> {
    let added = state().added.clone();
    ordered(linked().into_iter().chain(added))
}

/// `libraries` each name once (the first kept), by rank then name.
fn ordered(libraries: impl IntoIterator<Item = Library>) -> Vec<Library> {
    let mut all: Vec<Library> = Vec::new();
    for library in libraries {
        if !all.iter().any(|l| l.name == library.name) {
            all.push(library);
        }
    }
    all.sort_by(|a, b| a.rank.cmp(&b.rank).then_with(|| a.name.cmp(b.name)));
    all
}

/// Marks `name` done in `done` (under the lock): whether it wasn't (its hook is the caller's to run, outside the
/// lock: a hook may add a library).
fn claim(done: &mut Vec<&'static str>, name: &'static str) -> bool {
    if done.contains(&name) {
        return false;
    }
    done.push(name);
    true
}

/// Registers `library` explicitly (the app's `App::library(..)`): its hooks are called as a linked library's are.
/// Nothing if a library of its name is already there. Added after a phase ran, its hooks of that phase run now (on
/// the calling thread, the UI thread): register; JNI if `JNI_OnLoad` ran (Android: with the calling thread's env);
/// start if a platform is started.
pub fn add(library: Library) {
    {
        let mut s = state();
        let known = s.added.iter().any(|l| l.name == library.name) || linked().iter().any(|l| l.name == library.name);
        if known {
            return;
        }
        s.added.push(library);
    }
    catch_up();
}

/// The phases that ran, run for the libraries that missed them (added late).
fn catch_up() {
    let (registering, jni_loading, started) = {
        let s = state();
        (s.registering, s.jni_loading, s.started)
    };
    if registering {
        register_libraries();
    }
    #[cfg(target_os = "android")]
    if jni_loading && let Some(env) = crate::android::vm().and_then(|vm| vm.env()) {
        load_libraries_jni(env.raw().cast());
    }
    #[cfg(not(target_os = "android"))]
    let _ = jni_loading;
    if let Some(start) = started {
        start_with(start);
    }
}

/// The register phase: every library's [`on_register`](Library::on_register) not yet run, in order. Once per
/// library per process, whichever entry point calls it (and as many times as they do). The platforms call it.
pub fn register_libraries() {
    state().registering = true;
    for library in libraries() {
        let Some(hook) = library.register else { continue };
        // (claimed under the lock, run outside it: a hook may add a library)
        let claimed = claim(&mut state().registered, library.name);
        if claimed {
            hook();
        }
    }
}

/// Android's `JNI_OnLoad`: every library's [`on_jni_load`](Library::on_jni_load) not yet run, with the loading
/// thread's `env` (a `JNIEnv *`), in order, after the register phase. The Android platform calls it.
pub fn load_libraries_jni(env: *mut c_void) {
    register_libraries();
    state().jni_loading = true;
    let load = JniLoad { env };
    for library in libraries() {
        let Some(hook) = library.jni_load else { continue };
        // (claimed under the lock, run outside it: a hook may add a library)
        let claimed = claim(&mut state().jni_loaded, library.name);
        if claimed {
            hook(&load);
        }
    }
}

/// The platform starts: every library's [`on_start`](Library::on_start), in order, after the register phase; those
/// started on it already (a second entry point) not again. The platforms call it (Android's with
/// [`Start::android`]).
pub fn start_libraries(start: Start) {
    register_libraries();
    {
        let mut s = state();
        if s.started.is_some_and(|on| on.platform != start.platform) {
            // (another platform without a stop between: a new start)
            s.started_names.clear();
        }
        s.started = Some(start);
    }
    if kompoz_runtime::environment::var("KOMPOZ_LOG_LIBRARIES").is_some_and(|v| !v.is_empty() && v != "0") {
        let names: Vec<&str> = libraries().iter().map(|l| l.name).collect();
        crate::system::log(&format!("kompoz: libraries on {:?}: {}", start.platform, names.join(", ")));
    }
    start_with(start);
}

/// The start hooks not yet run on the started platform.
fn start_with(start: Start) {
    for library in libraries() {
        let Some(hook) = library.start else { continue };
        // (claimed under the lock, run outside it: a hook may add a library)
        let claimed = claim(&mut state().started_names, library.name);
        if claimed {
            hook(&start);
        }
    }
}

/// The platform stops: the [`on_stop`](Library::on_stop) of every library started on it, in the reverse order.
/// Nothing if no platform is started. The platforms call it.
pub fn stop_libraries(platform: PlatformKind) {
    let started = {
        let mut s = state();
        if s.started.take().is_none() {
            return;
        }
        std::mem::take(&mut s.started_names)
    };
    let stop = Stop { platform };
    for library in libraries().into_iter().rev() {
        if let Some(hook) = library.stop
            && started.contains(&library.name)
        {
            hook(&stop);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn named(name: &'static str, rank: i32) -> Library {
        Library::new(name).rank(rank)
    }

    #[test]
    fn libraries_are_ordered_by_rank_then_name_each_name_once() {
        let order = ordered([named("b", 0), named("a", 0), named("c", -1), named("a", 5), named("d", 2)]);
        let names: Vec<(&str, i32)> = order.iter().map(|l| (l.name(), l.rank_of())).collect();
        assert_eq!(names, [("c", -1), ("a", 0), ("b", 0), ("d", 2)]);
    }

    #[test]
    fn hooks_are_kept_by_the_const_builder() {
        fn start(_: &Start) {}
        fn stop(_: &Stop) {}
        fn register() {}
        const L: Library = Library::new("x").rank(3).on_register(register).on_start(start).on_stop(stop);
        assert_eq!(L.name(), "x");
        assert_eq!(L.rank_of(), 3);
        assert!(L.register.is_some() && L.start.is_some() && L.stop.is_some() && L.jni_load.is_none());
    }

    #[test]
    fn a_name_is_claimed_once() {
        let mut done = Vec::new();
        assert!(claim(&mut done, "a"));
        assert!(!claim(&mut done, "a"));
        assert!(claim(&mut done, "b"));
    }
}
